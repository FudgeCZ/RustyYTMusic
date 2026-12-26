use anyhow::{Context, Result};
use sha1::{Digest, Sha1};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const YTM_ORIGIN: &str = "https://music.youtube.com";

/// Extracts a specific named cookie value from a `Cookie` header string.
pub fn extract_cookie(cookie_header: &str, name: &str) -> Option<String> {
    for part in cookie_header.split(';') {
        let trimmed = part.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim() == name && !v.trim().is_empty() {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

/// Extracts the `SAPISID` (or `__Secure-3PAPISID` / `__Secure-1PAPISID`) cookie value from a Cookie header string.
pub fn extract_sapisid(cookie_header: &str) -> Option<String> {
    extract_cookie(cookie_header, "SAPISID")
        .or_else(|| extract_cookie(cookie_header, "__Secure-3PAPISID"))
        .or_else(|| extract_cookie(cookie_header, "__Secure-1PAPISID"))
}

/// Computes YouTube's full multi-scheme `Authorization` header:
/// `SAPISIDHASH <ts>_<sha1> SAPISID1PHASH <ts>_<sha1> SAPISID3PHASH <ts>_<sha1>`.
/// Sending all available schemes ensures YouTube Music WEB_REMIX (client 67) honors
/// personalized Home, Liked Songs, Library, and Recommendations on modern Google sessions.
pub fn sapisid_hash_header(cookie_header: &str) -> Option<String> {
    let unix_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();

    let mut schemes = Vec::new();
    if let Some(s) = extract_sapisid(cookie_header) {
        let digest = sha1_hex(&format!("{unix_secs} {s} {YTM_ORIGIN}"));
        schemes.push(format!("SAPISIDHASH {unix_secs}_{digest}"));
    }
    if let Some(s1) = extract_cookie(cookie_header, "__Secure-1PAPISID") {
        let digest = sha1_hex(&format!("{unix_secs} {s1} {YTM_ORIGIN}"));
        schemes.push(format!("SAPISID1PHASH {unix_secs}_{digest}"));
    }
    if let Some(s3) = extract_cookie(cookie_header, "__Secure-3PAPISID") {
        let digest = sha1_hex(&format!("{unix_secs} {s3} {YTM_ORIGIN}"));
        schemes.push(format!("SAPISID3PHASH {unix_secs}_{digest}"));
    }

    if schemes.is_empty() {
        None
    } else {
        Some(schemes.join(" "))
    }
}

fn sha1_hex(input: &str) -> String {
    let mut hasher = Sha1::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn sapisid_hash_at(sapisid: &str, unix_secs: u64, origin: &str) -> String {
    let digest = sha1_hex(&format!("{unix_secs} {sapisid} {origin}"));
    format!("SAPISIDHASH {unix_secs}_{digest}")
}

/// Attempts to import unencrypted YouTube Music session cookies from the YTM Desktop App
/// (`%APPDATA%\YouTube Music\Network\Cookies`). Copies the DB to a temporary file first
/// to avoid locking issues.
pub fn import_ytm_desktop_cookies() -> Result<String> {
    let base = directories::BaseDirs::new().context("No roaming AppData directory")?;
    let cookie_db: PathBuf = base
        .config_dir()
        .join("YouTube Music")
        .join("Network")
        .join("Cookies");
    if !cookie_db.exists() {
        anyhow::bail!(
            "YouTube Music desktop cookie store not found at {}",
            cookie_db.display()
        );
    }

    static IMPORT_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = IMPORT_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let ts_ns = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_path = std::env::temp_dir().join(format!(
        "rytm_cookie_import_{}_{seq}_{ts_ns}.sqlite",
        std::process::id()
    ));
    let tmp_wal = tmp_path.with_extension("sqlite-wal");
    let tmp_shm = tmp_path.with_extension("sqlite-shm");
    std::fs::copy(&cookie_db, &tmp_path).with_context(|| {
        "Could not copy YTM Desktop Cookies DB (close YouTube Music Desktop App first and retry)"
    })?;
    let src_wal = cookie_db.with_file_name("Cookies-wal");
    let src_shm = cookie_db.with_file_name("Cookies-shm");
    if src_wal.exists() {
        let _ = std::fs::copy(&src_wal, &tmp_wal);
    }
    if src_shm.exists() {
        let _ = std::fs::copy(&src_shm, &tmp_shm);
    }

    let result = (|| -> Result<String> {
        let conn = rusqlite::Connection::open_with_flags(
            &tmp_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        let wanted = [
            "LOGIN_INFO",
            "APISID",
            "HSID",
            "SAPISID",
            "SID",
            "SSID",
            "SIDCC",
            "PREF",
            "SOCS",
            "CONSENT",
            "YSC",
            "VISITOR_INFO1_LIVE",
            "__Secure-1PAPISID",
            "__Secure-1PSID",
            "__Secure-1PSIDTS",
            "__Secure-1PSIDCC",
            "__Secure-3PAPISID",
            "__Secure-3PSID",
            "__Secure-3PSIDTS",
            "__Secure-3PSIDCC",
        ];
        let mut stmt = conn.prepare(
            "SELECT name, value FROM cookies WHERE (host_key LIKE '%youtube.com' OR host_key LIKE '%google.com') AND value != ''",
        )?;
        let mut pairs: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows.flatten() {
            if wanted.contains(&row.0.as_str()) {
                pairs.insert(row.0, row.1);
            }
        }
        if !pairs.contains_key("SAPISID")
            && !pairs.contains_key("__Secure-3PAPISID")
            && !pairs.contains_key("__Secure-1PAPISID")
        {
            anyhow::bail!(
                "No usable unencrypted SAPISID cookie found in YTM Desktop DB (it may be Chromium-encrypted; use Google Sign-In instead)."
            );
        }
        Ok(pairs
            .into_iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("; "))
    })();

    let _ = std::fs::remove_file(&tmp_path);
    let _ = std::fs::remove_file(&tmp_wal);
    let _ = std::fs::remove_file(&tmp_shm);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sapisid_hash_matches_spec() {
        // Spec: SHA1("<unix_secs> <SAPISID> <origin>")
        let h = sapisid_hash_at("test_sapisid", 1_700_000_000, "https://music.youtube.com");
        assert!(h.starts_with("SAPISIDHASH 1700000000_"));
        assert_eq!(h.len(), "SAPISIDHASH 1700000000_".len() + 40);
        let expected_sha1 = sha1_hex("1700000000 test_sapisid https://music.youtube.com");
        assert_eq!(h, format!("SAPISIDHASH 1700000000_{expected_sha1}"));
    }

    #[test]
    fn extract_sapisid_works() {
        let c = "SID=abc; SAPISID=xyz/123; HSID=def";
        assert_eq!(extract_sapisid(c).as_deref(), Some("xyz/123"));
    }
}
