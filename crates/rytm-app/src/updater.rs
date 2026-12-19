use rytm_core::AppPaths;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tracing::{info, warn};

const RELEASES_API_URL: &str = "https://api.github.com/repos/FudgeCZ/RustyYTMusic/releases/latest";
const RELEASES_PAGE_URL: &str = "https://github.com/FudgeCZ/RustyYTMusic/releases/latest";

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

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    let parse = |s: &str| -> (u32, u32, u32) {
        let mut parts = s.trim_start_matches('v').split('.').map(|p| {
            p.chars()
                .take_while(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse::<u32>()
                .unwrap_or(0)
        });
        (
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
            parts.next().unwrap_or(0),
        )
    };
    parse(latest) > parse(current)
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

pub fn parse_release_candidate(doc: &serde_json::Value, current_version: &str) -> Option<ReleaseCandidate> {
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
            if lower.ends_with(".exe") && lower.contains("setup") {
                installer_url = dl.map(String::from);
                installer_name = Some(name.to_string());
            } else if lower.ends_with(".exe.sha256") && lower.contains("setup") {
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

/// Checks GitHub Releases for a newer version and, when a Windows Setup `.exe` asset is found,
/// downloads it automatically into `%LOCALAPPDATA%\RustyYTMusic\updates\` and verifies its SHA-256 checksum
/// if a companion `.sha256` asset is published.
pub async fn check_and_download_update(paths_root: PathBuf) -> Result<AutoUpdateResult, String> {
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .user_agent(concat!("RustyYTMusic/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = http
        .get(RELEASES_API_URL)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(AutoUpdateResult::UpToDate);
    }
    if !resp.status().is_success() {
        return Err(format!("GitHub returned HTTP {}", resp.status()));
    }

    let doc: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let Some(cand) = parse_release_candidate(&doc, env!("CARGO_PKG_VERSION")) else {
        return Ok(AutoUpdateResult::UpToDate);
    };

    let (Some(dl_url), Some(file_name)) = (cand.installer_url.clone(), cand.installer_name.clone())
    else {
        return Ok(AutoUpdateResult::AvailableNoInstaller {
            version: cand.version,
            html_url: cand.html_url,
        });
    };

    let updates_dir = paths_root.join("updates");
    std::fs::create_dir_all(&updates_dir).map_err(|e| e.to_string())?;
    // Sanitize filename to a single segment so a malformed release can never traverse directories.
    let safe_name = Path::new(&file_name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("RustyYTMusic-Setup.exe");
    let dest = updates_dir.join(safe_name);

    let expected_sha = if let Some(sha_url) = &cand.sha256_url {
        match http.get(sha_url).send().await {
            Ok(r) if r.status().is_success() => r
                .text()
                .await
                .ok()
                .and_then(|t| parse_sha256_text(&t)),
            _ => None,
        }
    } else {
        None
    };

    // Reuse an already-downloaded verified installer if present.
    if dest.exists() {
        if let Some(exp) = &expected_sha {
            if let Ok(existing_hash) = sha256_file(&dest) {
                if existing_hash == *exp {
                    info!("Reusing verified cached update installer {}", dest.display());
                    return Ok(AutoUpdateResult::ReadyToInstall(ReadyUpdate {
                        version: cand.version,
                        html_url: cand.html_url,
                        installer_path: dest,
                        sha256_verified: true,
                    }));
                }
            }
        }
    }

    info!("Downloading RustyYTMusic update v{} in background…", cand.version);
    let bytes = http
        .get(&dl_url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .bytes()
        .await
        .map_err(|e| e.to_string())?;

    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let actual_hex = hex::encode(hasher.finalize());

    let mut sha256_verified = false;
    if let Some(exp) = &expected_sha {
        if actual_hex != *exp {
            warn!("Downloaded update SHA-256 mismatch (expected {exp}, got {actual_hex})");
            return Err("Downloaded update failed SHA-256 integrity check".into());
        }
        sha256_verified = true;
    }

    let tmp_dest = dest.with_extension("exe.part");
    std::fs::write(&tmp_dest, &bytes).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&dest);
    std::fs::rename(&tmp_dest, &dest).map_err(|e| e.to_string())?;
    info!(
        "Update v{} ready at {} (sha256_verified={sha256_verified})",
        cand.version,
        dest.display()
    );

    Ok(AutoUpdateResult::ReadyToInstall(ReadyUpdate {
        version: cand.version,
        html_url: cand.html_url,
        installer_path: dest,
        sha256_verified,
    }))
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    let data = std::fs::read(path)?;
    let mut hasher = Sha256::new();
    hasher.update(&data);
    Ok(hex::encode(hasher.finalize()))
}

/// Launches the downloaded Inno Setup installer cleanly in passive mode (modern progress bar,
/// closes running instance, relaunches app automatically when done).
pub fn launch_installer_and_restart(installer_path: &Path) -> std::io::Result<()> {
    let _ = AppPaths::init();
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
    fn parse_release_candidate_finds_installer_and_sha256() {
        let doc = serde_json::json!({
            "tag_name": "v0.3.0",
            "html_url": "https://github.com/FudgeCZ/RustyYTMusic/releases/tag/v0.3.0",
            "assets": [
                {
                    "name": "RustyYTMusic-Setup-v0.3.0.exe",
                    "browser_download_url": "https://example.com/setup.exe"
                },
                {
                    "name": "RustyYTMusic-Setup-v0.3.0.exe.sha256",
                    "browser_download_url": "https://example.com/setup.exe.sha256"
                },
                {
                    "name": "RustyYTMusic-Portable-v0.3.0-x64.zip",
                    "browser_download_url": "https://example.com/portable.zip"
                }
            ]
        });
        let cand = parse_release_candidate(&doc, "0.2.0").expect("should find v0.3.0");
        assert_eq!(cand.version, "0.3.0");
        assert_eq!(cand.installer_url.as_deref(), Some("https://example.com/setup.exe"));
        assert_eq!(cand.sha256_url.as_deref(), Some("https://example.com/setup.exe.sha256"));
        assert!(parse_release_candidate(&doc, "0.3.0").is_none());
    }
}
