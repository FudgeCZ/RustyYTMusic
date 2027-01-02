use anyhow::{Context, Result};
use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const YTM_ORIGIN: &str = "https://music.youtube.com";

/// Offset between Chromium's Windows epoch (1601-01-01) and Unix epoch (1970-01-01) in microseconds.
const CHROMIUM_EPOCH_OFFSET_US: i64 = 11_644_473_600_000_000;

/// Strict host allowlist ordered from lowest to highest priority so `.youtube.com` wins last.
const ALLOWED_COOKIE_HOSTS: [&str; 3] = [".google.com", "music.youtube.com", ".youtube.com"];

const WANTED_COOKIES: [&str; 20] = [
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

struct TempFilesGuard(Vec<PathBuf>);

impl Drop for TempFilesGuard {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Sanitizes a raw user-supplied or stored `Cookie` header string:
/// strips an optional leading `Cookie:` prefix (case-insensitive) and removes CR/LF/NUL characters.
pub fn sanitize_cookie_header(raw: &str) -> Option<String> {
    let without_ctl: String = raw
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n' | '\0'))
        .collect();
    let trimmed = without_ctl.trim();
    let stripped = if trimmed.len() >= 7 && trimmed[..7].eq_ignore_ascii_case("cookie:") {
        trimmed[7..].trim()
    } else {
        trimmed
    };
    if stripped.is_empty() {
        None
    } else {
        Some(stripped.to_string())
    }
}

/// Sanitizes an individual cookie name or value extracted from SQLite,
/// removing CR, LF, NUL, and `;` delimiter characters.
fn sanitize_cookie_token(raw: &str) -> String {
    raw.chars()
        .filter(|c| !matches!(c, '\r' | '\n' | '\0' | ';'))
        .collect::<String>()
        .trim()
        .to_string()
}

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

/// Computes YouTube's full multi-scheme `Authorization` header for `YTM_ORIGIN`:
/// `SAPISIDHASH <ts>_<sha1> SAPISID1PHASH <ts>_<sha1> SAPISID3PHASH <ts>_<sha1>`.
pub fn sapisid_hash_header(cookie_header: &str) -> Option<String> {
    sapisid_hash_header_for_origin(cookie_header, YTM_ORIGIN)
}

/// Computes YouTube's full multi-scheme `Authorization` header for the given `origin`.
pub fn sapisid_hash_header_for_origin(cookie_header: &str, origin: &str) -> Option<String> {
    let unix_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();

    let mut schemes = Vec::new();
    if let Some(s) = extract_sapisid(cookie_header) {
        let digest = sha1_hex(&format!("{unix_secs} {s} {origin}"));
        schemes.push(format!("SAPISIDHASH {unix_secs}_{digest}"));
    }
    if let Some(s1) = extract_cookie(cookie_header, "__Secure-1PAPISID") {
        let digest = sha1_hex(&format!("{unix_secs} {s1} {origin}"));
        schemes.push(format!("SAPISID1PHASH {unix_secs}_{digest}"));
    }
    if let Some(s3) = extract_cookie(cookie_header, "__Secure-3PAPISID") {
        let digest = sha1_hex(&format!("{unix_secs} {s3} {origin}"));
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

fn now_chromium_utc_us() -> i64 {
    let unix_us = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros() as i64)
        .unwrap_or(0);
    unix_us.saturating_add(CHROMIUM_EPOCH_OFFSET_US)
}

/// Attempts to import unencrypted YouTube Music session cookies from the YTM Desktop App
/// (`%APPDATA%\YouTube Music\Network\Cookies`). Copies the DB (and WAL/SHM sidecars) to a
/// temporary file first to avoid locking issues, with automatic cleanup via `Drop`.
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
    import_cookies_from_db(&cookie_db)
}

/// Reads and validates unexpired YouTube/Google cookies from a Chromium SQLite cookie DB.
pub(crate) fn import_cookies_from_db(cookie_db: &Path) -> Result<String> {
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
    let _cleanup = TempFilesGuard(vec![tmp_path.clone(), tmp_wal.clone(), tmp_shm.clone()]);

    std::fs::copy(cookie_db, &tmp_path).with_context(|| {
        "Could not copy YTM Desktop Cookies DB (close YouTube Music Desktop App first and retry)"
    })?;

    let src_wal = cookie_db.with_file_name("Cookies-wal");
    if src_wal.exists() {
        std::fs::copy(&src_wal, &tmp_wal).with_context(|| {
            format!(
                "Could not copy SQLite WAL sidecar {} (close YouTube Music Desktop App and retry)",
                src_wal.display()
            )
        })?;
    }
    let src_shm = cookie_db.with_file_name("Cookies-shm");
    if src_shm.exists() {
        std::fs::copy(&src_shm, &tmp_shm).with_context(|| {
            format!(
                "Could not copy SQLite SHM sidecar {} (close YouTube Music Desktop App and retry)",
                src_shm.display()
            )
        })?;
    }

    let conn = rusqlite::Connection::open_with_flags(
        &tmp_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;

    let now_us = now_chromium_utc_us();
    let mut stmt = conn.prepare(
        "SELECT host_key, name, value, encrypted_value, expires_utc
         FROM cookies
         WHERE host_key IN ('.google.com', 'music.youtube.com', '.youtube.com')
           AND (expires_utc = 0 OR expires_utc > ?1)
         ORDER BY CASE host_key
             WHEN '.google.com' THEN 1
             WHEN 'music.youtube.com' THEN 2
             WHEN '.youtube.com' THEN 3
             ELSE 0
         END ASC",
    )?;

    let mut pairs: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    let mut saw_v20 = false;
    let mut saw_v10 = false;

    let rows = stmt.query_map([now_us], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, Vec<u8>>(3).unwrap_or_default(),
            r.get::<_, i64>(4)?,
        ))
    })?;

    for row in rows {
        let (host_key, raw_name, raw_value, enc_value, _expires) = row?;
        if !ALLOWED_COOKIE_HOSTS.contains(&host_key.as_str()) {
            continue;
        }
        let name = sanitize_cookie_token(&raw_name);
        if !WANTED_COOKIES.contains(&name.as_str()) {
            continue;
        }
        let value = sanitize_cookie_token(&raw_value);
        if !value.is_empty() {
            pairs.insert(name, value);
        } else if enc_value.starts_with(b"v20") {
            saw_v20 = true;
        } else if enc_value.starts_with(b"v10") || enc_value.starts_with(b"v11") {
            saw_v10 = true;
        }
    }

    if !pairs.contains_key("SAPISID")
        && !pairs.contains_key("__Secure-3PAPISID")
        && !pairs.contains_key("__Secure-1PAPISID")
    {
        if saw_v20 {
            anyhow::bail!(
                "YTM Desktop cookies are protected by Chromium App-Bound Encryption (v20) and cannot be imported directly. Use Google Sign-In instead."
            );
        }
        if saw_v10 {
            anyhow::bail!(
                "YTM Desktop cookies are encrypted with Chromium DPAPI/AES-256-GCM (v10). Use Google Sign-In or paste a Cookie header instead."
            );
        }
        anyhow::bail!(
            "No usable unexpired SAPISID cookie found in YTM Desktop DB (use Google Sign-In instead)."
        );
    }

    Ok(pairs
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_cookie_db(path: &Path) -> rusqlite::Connection {
        let conn = rusqlite::Connection::open(path).unwrap();
        conn.execute(
            "CREATE TABLE cookies (
                host_key TEXT NOT NULL,
                name TEXT NOT NULL,
                value TEXT NOT NULL,
                encrypted_value BLOB NOT NULL,
                expires_utc INTEGER NOT NULL
            )",
            [],
        )
        .unwrap();
        conn
    }

    #[test]
    fn sapisid_hash_matches_spec() {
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

    #[test]
    fn sanitize_cookie_strips_prefix_and_crlf() {
        assert_eq!(
            sanitize_cookie_header("  Cookie: SID=abc;\r\n SAPISID=xyz\0 ").as_deref(),
            Some("SID=abc; SAPISID=xyz")
        );
        assert_eq!(
            sanitize_cookie_header("cookie: SAPISID=123").as_deref(),
            Some("SAPISID=123")
        );
        assert_eq!(sanitize_cookie_header("   \r\n  "), None);
    }

    #[test]
    fn import_db_orders_hosts_filters_expired_and_sanitizes() {
        let db_path = std::env::temp_dir().join(format!(
            "rytm_auth_test_ok_{}.sqlite",
            std::process::id()
        ));
        let _guard = TempFilesGuard(vec![db_path.clone()]);
        let conn = create_test_cookie_db(&db_path);
        let future = now_chromium_utc_us() + 86_400_000_000;
        let past = now_chromium_utc_us() - 86_400_000_000;

        conn.execute(
            "INSERT INTO cookies VALUES (?1, ?2, ?3, X'', ?4)",
            rusqlite::params![".google.com", "SAPISID", "from_google", future],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO cookies VALUES (?1, ?2, ?3, X'', ?4)",
            rusqlite::params!["music.youtube.com", "SAPISID", "from_music", future],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO cookies VALUES (?1, ?2, ?3, X'', ?4)",
            rusqlite::params![".youtube.com", "SAPISID", "from_yt\r\n;evil=1", future],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO cookies VALUES (?1, ?2, ?3, X'', ?4)",
            rusqlite::params!["studio.youtube.com", "SID", "bad_host", future],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO cookies VALUES (?1, ?2, ?3, X'', ?4)",
            rusqlite::params![".youtube.com", "HSID", "expired_val", past],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO cookies VALUES (?1, ?2, ?3, X'', ?4)",
            rusqlite::params![".youtube.com", "SID", "session_sid", 0],
        )
        .unwrap();
        drop(conn);

        let cookie = import_cookies_from_db(&db_path).unwrap();
        assert_eq!(extract_cookie(&cookie, "SAPISID").as_deref(), Some("from_ytevil=1"));
        assert_eq!(extract_cookie(&cookie, "SID").as_deref(), Some("session_sid"));
        assert_eq!(extract_cookie(&cookie, "HSID"), None);
    }

    #[test]
    fn import_db_reports_v10_and_v20_encryption_errors() {
        let future = now_chromium_utc_us() + 86_400_000_000;

        for (tag, prefix, expected_substr) in [
            ("v10", b"v10secret".as_slice(), "v10"),
            ("v20", b"v20secret".as_slice(), "v20"),
        ] {
            let db_path = std::env::temp_dir().join(format!(
                "rytm_auth_test_{tag}_{}.sqlite",
                std::process::id()
            ));
            let _guard = TempFilesGuard(vec![db_path.clone()]);
            let conn = create_test_cookie_db(&db_path);
            conn.execute(
                "INSERT INTO cookies VALUES ('.youtube.com', 'SAPISID', '', ?1, ?2)",
                rusqlite::params![prefix, future],
            )
            .unwrap();
            drop(conn);

            let err = import_cookies_from_db(&db_path).unwrap_err().to_string();
            assert!(
                err.contains(expected_substr),
                "expected '{expected_substr}' in error '{err}'"
            );
        }
    }
}
