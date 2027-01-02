use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tracing::{info, warn};

const RELEASES_API_URL: &str = "https://api.github.com/repos/FudgeCZ/RustyYTMusic/releases/latest";
const RELEASES_PAGE_URL: &str = "https://github.com/FudgeCZ/RustyYTMusic/releases/latest";
const UPDATE_ALLOWED_HOSTS: &[&str] = &[
    "github.com",
    "api.github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];
const MAX_API_JSON_BYTES: usize = 1024 * 1024;
const MAX_SHA256_BYTES: usize = 4 * 1024;
const MAX_INSTALLER_BYTES: u64 = 150 * 1024 * 1024;

/// Records the verified SHA-256 digest of the downloaded installer so
/// `launch_installer_and_restart` can re-verify immediately prior to execution
/// without breaking existing callers.
static VERIFIED_INSTALLER_SHA256: Mutex<Option<(PathBuf, String)>> = Mutex::new(None);

#[derive(Debug, Clone)]
pub struct ReleaseCandidate {
    pub version: String,
    pub html_url: String,
    pub installer_url: Option<String>,
    pub installer_name: Option<String>,
    pub sha256_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ReadyUpdate {
    pub version: String,
    pub html_url: String,
    pub installer_path: PathBuf,
    pub sha256_verified: bool,
}

#[derive(Debug, Clone)]
pub enum AutoUpdateResult {
    UpToDate,
    AvailableNoInstaller {
        version: String,
        html_url: String,
    },
    ReadyToInstall(ReadyUpdate),
}

pub fn is_allowed_update_url(url: &reqwest::Url) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    url.host_str()
        .is_some_and(|h| UPDATE_ALLOWED_HOSTS.iter().any(|allowed| h.eq_ignore_ascii_case(allowed)))
}

pub fn is_allowed_update_url_str(raw: &str) -> bool {
    reqwest::Url::parse(raw)
        .ok()
        .is_some_and(|u| is_allowed_update_url(&u))
}

fn parse_version_tuple(s: &str) -> Option<(u32, u32, u32)> {
    let trimmed = s.trim().trim_start_matches('v');
    let without_build = trimmed.split('+').next().unwrap_or(trimmed);
    // Reject prerelease suffixes so tags like `0.6.1-rc.1` are never treated as stable releases.
    if without_build.contains('-') {
        return None;
    }
    let mut parts = without_build.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Derives a safe single-segment installer filename strictly from validated `major.minor.patch`
/// components, eliminating NTFS ADS (`:stream`), reserved device names, and traversal.
pub fn safe_installer_filename(version: &str) -> Option<String> {
    let (maj, min, pat) = parse_version_tuple(version)?;
    Some(format!("RustyYTMusic-Setup-v{maj}.{min}.{pat}.exe"))
}

pub fn is_portable_runtime() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|dir| dir.join("portable.flag").is_file()))
        .unwrap_or(false)
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    let Some(lat) = parse_version_tuple(latest) else {
        return false;
    };
    let cur = parse_version_tuple(current).unwrap_or((0, 0, 0));
    lat > cur
}

pub fn parse_sha256_text(raw: &str) -> Option<String> {
    let token = raw.trim().split_whitespace().next()?;
    let clean = token.trim().to_ascii_lowercase();
    if clean.len() == 64 && clean.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(clean)
    } else {
        None
    }
}

pub fn parse_release_candidate(
    doc: &serde_json::Value,
    current_version: &str,
) -> Option<ReleaseCandidate> {
    if doc
        .get("prerelease")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    {
        return None;
    }
    let tag = doc
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim_start_matches('v')
        .to_string();
    if tag.is_empty() || !is_newer_version(&tag, current_version) {
        return None;
    }

    let html_url = doc
        .get("html_url")
        .and_then(|v| v.as_str())
        .filter(|u| is_allowed_update_url_str(u))
        .unwrap_or(RELEASES_PAGE_URL)
        .to_string();

    let mut installer_url = None;
    let mut installer_name = None;
    let mut sha256_url = None;

    if let Some(assets) = doc.get("assets").and_then(|v| v.as_array()) {
        for a in assets {
            let name = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let lower = name.to_lowercase();
            let dl = a.get("browser_download_url").and_then(|v| v.as_str());
            if installer_url.is_none() && lower.ends_with(".exe") && lower.contains("setup") {
                installer_url = dl.map(String::from);
                installer_name = Some(name.to_string());
            } else if sha256_url.is_none()
                && lower.ends_with(".exe.sha256")
                && lower.contains("setup")
            {
                sha256_url = dl.map(String::from);
            }
        }
    }

    Some(ReleaseCandidate {
        version: tag,
        html_url,
        installer_url,
        installer_name,
        sha256_url,
    })
}

fn build_update_http_client() -> Result<reqwest::Client, String> {
    let redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("Too many redirects while checking for updates");
        }
        if !is_allowed_update_url(attempt.url()) {
            let msg = format!(
                "Blocked redirect to untrusted update host: {}",
                attempt.url()
            );
            return attempt.error(msg);
        }
        attempt.follow()
    });
    reqwest::Client::builder()
        .https_only(true)
        .redirect(redirect_policy)
        .connect_timeout(Duration::from_secs(15))
        .user_agent(concat!("RustyYTMusic/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())
}

async fn read_bounded_bytes(
    mut resp: reqwest::Response,
    max_bytes: usize,
    timeout_msg: &str,
) -> Result<Vec<u8>, String> {
    if resp
        .content_length()
        .is_some_and(|len| len > max_bytes as u64)
    {
        return Err(format!("Response exceeded {max_bytes}-byte safety limit"));
    }
    let mut out = Vec::new();
    while let Some(chunk) = tokio::time::timeout(Duration::from_secs(30), resp.chunk())
        .await
        .map_err(|_| timeout_msg.to_string())?
        .map_err(|e| e.to_string())?
    {
        if out.len().saturating_add(chunk.len()) > max_bytes {
            return Err(format!("Response exceeded {max_bytes}-byte safety limit"));
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

fn record_verified_installer(path: &Path, sha256_hex: &str) {
    let mut guard = VERIFIED_INSTALLER_SHA256
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    *guard = Some((path.to_path_buf(), sha256_hex.to_ascii_lowercase()));
}

fn lookup_verified_installer_hash(path: &Path) -> Option<String> {
    let guard = VERIFIED_INSTALLER_SHA256
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let (recorded, hash) = guard.as_ref()?;
    if recorded == path {
        return Some(hash.clone());
    }
    let rec_canon = std::fs::canonicalize(recorded).ok();
    let path_canon = std::fs::canonicalize(path).ok();
    if rec_canon.is_some() && rec_canon == path_canon {
        Some(hash.clone())
    } else {
        None
    }
}

/// Checks GitHub Releases for a newer version and, when a Windows Setup `.exe` asset is found
/// (and not running in portable mode), downloads it into `%LOCALAPPDATA%\RustyYTMusic\updates\`
/// and verifies its SHA-256 checksum.
pub async fn check_and_download_update(paths_root: PathBuf) -> Result<AutoUpdateResult, String> {
    check_and_download_update_with_mode(paths_root, is_portable_runtime()).await
}

pub async fn check_and_download_update_with_mode(
    paths_root: PathBuf,
    is_portable: bool,
) -> Result<AutoUpdateResult, String> {
    let http = build_update_http_client()?;

    let resp = tokio::time::timeout(Duration::from_secs(30), http.get(RELEASES_API_URL).send())
        .await
        .map_err(|_| "Update check timed out".to_string())?
        .map_err(|e| e.to_string())?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(AutoUpdateResult::UpToDate);
    }
    if !resp.status().is_success() {
        return Err(format!("GitHub returned HTTP {}", resp.status()));
    }

    let json_bytes = read_bounded_bytes(resp, MAX_API_JSON_BYTES, "Update metadata read timed out").await?;
    let doc: serde_json::Value =
        serde_json::from_slice(&json_bytes).map_err(|e| format!("Invalid update metadata JSON: {e}"))?;
    let Some(cand) = parse_release_candidate(&doc, env!("CARGO_PKG_VERSION")) else {
        return Ok(AutoUpdateResult::UpToDate);
    };

    if is_portable {
        info!(
            "Portable mode detected; skipping silent installer download for v{}",
            cand.version
        );
        return Ok(AutoUpdateResult::AvailableNoInstaller {
            version: cand.version,
            html_url: cand.html_url,
        });
    }

    let (Some(dl_url), Some(safe_name)) = (
        cand.installer_url.clone(),
        safe_installer_filename(&cand.version),
    ) else {
        return Ok(AutoUpdateResult::AvailableNoInstaller {
            version: cand.version,
            html_url: cand.html_url,
        });
    };

    if !is_allowed_update_url_str(&dl_url) {
        warn!("Blocked untrusted update installer URL: {dl_url}");
        return Ok(AutoUpdateResult::AvailableNoInstaller {
            version: cand.version,
            html_url: cand.html_url,
        });
    }

    let updates_dir = paths_root.join("updates");
    tokio::fs::create_dir_all(&updates_dir)
        .await
        .map_err(|e| e.to_string())?;
    let dest = updates_dir.join(&safe_name);

    let expected_sha = if let Some(sha_url) = &cand.sha256_url {
        if !is_allowed_update_url_str(sha_url) {
            warn!("Blocked untrusted update SHA-256 URL: {sha_url}");
            None
        } else {
            match tokio::time::timeout(Duration::from_secs(30), http.get(sha_url).send()).await {
                Ok(Ok(r)) if r.status().is_success() => {
                    read_bounded_bytes(r, MAX_SHA256_BYTES, "Checksum read timed out")
                        .await
                        .ok()
                        .and_then(|b| std::str::from_utf8(&b).ok().and_then(parse_sha256_text))
                }
                _ => None,
            }
        }
    } else {
        None
    };

    // Refuse auto-download / silent launch if no companion SHA-256 digest is available.
    let Some(exp) = expected_sha else {
        warn!(
            "Update v{} has no published SHA-256 checksum; falling back to manual download page",
            cand.version
        );
        return Ok(AutoUpdateResult::AvailableNoInstaller {
            version: cand.version,
            html_url: cand.html_url,
        });
    };

    // Reuse an already-downloaded verified installer if present.
    if tokio::fs::try_exists(&dest).await.unwrap_or(false) {
        let dest_for_hash = dest.clone();
        if let Ok(Ok(existing_hash)) =
            tokio::task::spawn_blocking(move || sha256_file(&dest_for_hash)).await
        {
            if existing_hash.eq_ignore_ascii_case(&exp) {
                info!("Reusing verified cached update installer {}", dest.display());
                record_verified_installer(&dest, &exp);
                return Ok(AutoUpdateResult::ReadyToInstall(ReadyUpdate {
                    version: cand.version,
                    html_url: cand.html_url,
                    installer_path: dest,
                    sha256_verified: true,
                }));
            }
        }
    }

    info!("Downloading RustyYTMusic update v{} in background…", cand.version);
    let mut dl_resp = tokio::time::timeout(Duration::from_secs(15), http.get(&dl_url).send())
        .await
        .map_err(|_| "Installer download timed out while connecting".to_string())?
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?;

    if dl_resp
        .content_length()
        .is_some_and(|len| len > MAX_INSTALLER_BYTES)
    {
        return Err(format!(
            "Installer exceeds safety limit ({} MiB)",
            MAX_INSTALLER_BYTES / (1024 * 1024)
        ));
    }

    let tmp_dest = dest.with_extension("exe.part");
    let mut file = tokio::fs::File::create(&tmp_dest)
        .await
        .map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();

    let download_res: Result<(), String> = async {
        let mut downloaded = 0u64;
        while let Some(chunk) = tokio::time::timeout(Duration::from_secs(30), dl_resp.chunk())
            .await
            .map_err(|_| "Installer download stalled (no data for 30 seconds)".to_string())?
            .map_err(|e| e.to_string())?
        {
            downloaded = downloaded
                .checked_add(chunk.len() as u64)
                .ok_or_else(|| "Installer download size overflow".to_string())?;
            if downloaded > MAX_INSTALLER_BYTES {
                return Err(format!(
                    "Installer exceeded safety limit ({} MiB)",
                    MAX_INSTALLER_BYTES / (1024 * 1024)
                ));
            }
            hasher.update(&chunk);
            file.write_all(&chunk).await.map_err(|e| e.to_string())?;
        }
        file.flush().await.map_err(|e| e.to_string())?;
        Ok(())
    }
    .await;
    drop(file);
    if let Err(e) = download_res {
        let _ = tokio::fs::remove_file(&tmp_dest).await;
        return Err(e);
    }

    let actual_hex = hex::encode(hasher.finalize());
    if !actual_hex.eq_ignore_ascii_case(&exp) {
        let _ = tokio::fs::remove_file(&tmp_dest).await;
        warn!("Downloaded update SHA-256 mismatch (expected {exp}, got {actual_hex})");
        return Err("Downloaded update failed SHA-256 integrity check".into());
    }

    let _ = tokio::fs::remove_file(&dest).await;
    tokio::fs::rename(&tmp_dest, &dest)
        .await
        .map_err(|e| e.to_string())?;
    record_verified_installer(&dest, &exp);
    info!(
        "Update v{} ready at {} (sha256_verified=true)",
        cand.version,
        dest.display()
    );

    Ok(AutoUpdateResult::ReadyToInstall(ReadyUpdate {
        version: cand.version,
        html_url: cand.html_url,
        installer_path: dest,
        sha256_verified: true,
    }))
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Launches the downloaded Inno Setup installer cleanly in passive mode (modern progress bar,
/// closes running instance, relaunches app automatically when done).
/// Refuses silent launch unless `sha256_verified` is `true`, not running in portable mode, and
/// the on-disk SHA-256 matches the previously verified digest immediately before spawning.
pub fn launch_installer_and_restart(
    installer_path: &Path,
    sha256_verified: bool,
) -> std::io::Result<()> {
    let expected = lookup_verified_installer_hash(installer_path);
    launch_installer_and_restart_verified(installer_path, sha256_verified, expected.as_deref())
}

pub fn launch_installer_and_restart_verified(
    installer_path: &Path,
    sha256_verified: bool,
    expected_sha256: Option<&str>,
) -> std::io::Result<()> {
    if !sha256_verified {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "Refusing to silently launch an unverified installer (missing SHA-256 verification)",
        ));
    }
    if is_portable_runtime() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "Refusing to silently run setup installer in portable mode",
        ));
    }
    let Some(expected) = expected_sha256.and_then(parse_sha256_text) else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "Refusing to silently launch installer without an expected SHA-256 digest",
        ));
    };
    let actual = sha256_file(installer_path)?;
    if !actual.eq_ignore_ascii_case(&expected) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "Installer SHA-256 changed before launch; aborting update",
        ));
    }
    std::process::Command::new(installer_path)
        .args([
            "/SILENT",
            "/CLOSEAPPLICATIONS",
            "/NORESTART",
            "/relaunch=1",
        ])
        .spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert!(is_newer_version("0.2.0", "0.1.0"));
        assert!(is_newer_version("v1.0.0", "0.9.9"));
        assert!(is_newer_version("0.2.1", "0.2.0"));
        assert!(!is_newer_version("0.2.0", "0.2.0"));
        assert!(!is_newer_version("0.1.9", "0.2.0"));
        assert!(!is_newer_version("0.6.1-rc.1", "0.6.0"));
        assert!(!is_newer_version("0.6.0-beta.2", "0.6.0"));
    }

    #[test]
    fn unverified_installer_refused() {
        let res = launch_installer_and_restart(Path::new("nonexistent.exe"), false);
        assert!(res.is_err());
        let res_no_hash =
            launch_installer_and_restart_verified(Path::new("nonexistent.exe"), true, None);
        assert!(res_no_hash.is_err());
    }

    #[test]
    fn parse_sha256_extracts_valid_digest() {
        let digest = "a".repeat(64);
        assert_eq!(
            parse_sha256_text(&format!("{digest}  RustyYTMusic-Setup-v0.2.0.exe\n")),
            Some(digest)
        );
        assert_eq!(parse_sha256_text("not-a-hash"), None);
    }

    #[test]
    fn update_url_allowlist_enforces_https_and_hosts() {
        assert!(is_allowed_update_url_str(
            "https://api.github.com/repos/FudgeCZ/RustyYTMusic/releases/latest"
        ));
        assert!(is_allowed_update_url_str(
            "https://github.com/FudgeCZ/RustyYTMusic/releases/download/v0.7.0/setup.exe"
        ));
        assert!(is_allowed_update_url_str(
            "https://objects.githubusercontent.com/some/path"
        ));
        assert!(is_allowed_update_url_str(
            "https://release-assets.githubusercontent.com/some/path"
        ));
        assert!(!is_allowed_update_url_str(
            "http://github.com/FudgeCZ/RustyYTMusic/releases/latest"
        ));
        assert!(!is_allowed_update_url_str(
            "https://evil.example/RustyYTMusic-Setup.exe"
        ));
    }

    #[test]
    fn safe_installer_filename_rejects_traversal_and_ads() {
        assert_eq!(
            safe_installer_filename("v0.7.1").as_deref(),
            Some("RustyYTMusic-Setup-v0.7.1.exe")
        );
        assert_eq!(
            safe_installer_filename("0.8.0+build.1").as_deref(),
            Some("RustyYTMusic-Setup-v0.8.0.exe")
        );
        assert_eq!(safe_installer_filename("../../evil.exe"), None);
        assert_eq!(safe_installer_filename("Setup.exe:stream.exe"), None);
        assert_eq!(safe_installer_filename("CON"), None);
        assert_eq!(safe_installer_filename("0.7.1-rc.1"), None);
    }

    #[test]
    fn parse_release_candidate_finds_installer_and_sha256() {
        let doc = serde_json::json!({
            "tag_name": "v0.3.0",
            "html_url": "https://github.com/FudgeCZ/RustyYTMusic/releases/tag/v0.3.0",
            "assets": [
                {
                    "name": "RustyYTMusic-Setup-v0.3.0.exe",
                    "browser_download_url": "https://github.com/FudgeCZ/RustyYTMusic/releases/download/v0.3.0/setup.exe"
                },
                {
                    "name": "RustyYTMusic-Setup-v0.3.0.exe.sha256",
                    "browser_download_url": "https://github.com/FudgeCZ/RustyYTMusic/releases/download/v0.3.0/setup.exe.sha256"
                },
                {
                    "name": "RustyYTMusic-Portable-v0.3.0-x64.zip",
                    "browser_download_url": "https://github.com/FudgeCZ/RustyYTMusic/releases/download/v0.3.0/portable.zip"
                }
            ]
        });
        let cand = parse_release_candidate(&doc, "0.2.0").expect("should find v0.3.0");
        assert_eq!(cand.version, "0.3.0");
        assert_eq!(
            cand.installer_url.as_deref(),
            Some("https://github.com/FudgeCZ/RustyYTMusic/releases/download/v0.3.0/setup.exe")
        );
        assert_eq!(
            cand.sha256_url.as_deref(),
            Some("https://github.com/FudgeCZ/RustyYTMusic/releases/download/v0.3.0/setup.exe.sha256")
        );
        assert!(parse_release_candidate(&doc, "0.3.0").is_none());
    }

    #[test]
    fn verify_before_launch_rejects_tampered_file() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!(
            "rytm_upd_tamper_{}_{nonce}.exe",
            std::process::id(),
        ));
        std::fs::write(&tmp, b"original-bytes").unwrap();
        let wrong_sha = "0".repeat(64);
        let res = launch_installer_and_restart_verified(&tmp, true, Some(&wrong_sha));
        let _ = std::fs::remove_file(&tmp);
        assert!(res.is_err());
    }
}
