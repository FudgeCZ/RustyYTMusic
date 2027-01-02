use sha2::{Digest, Sha256};
use std::io::{Read, Seek, SeekFrom};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering},
};
use std::thread;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tracing::{error, info, warn};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const FFMPEG_DOWNLOAD_URL: &str =
    "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip";
const FFMPEG_SHA256_URL: &str =
    "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip.sha256";
const FFMPEG_ALLOWED_HOSTS: &[&str] = &[
    "gyan.dev",
    "www.gyan.dev",
    "github.com",
    "objects.githubusercontent.com",
];
const FFMPEG_MAX_DOWNLOAD_BYTES: u64 = 250 * 1024 * 1024;
const FFMPEG_MAX_SHA256_BYTES: usize = 4 * 1024;
const FFMPEG_MAX_EXTRACT_BYTES: u64 = 600 * 1024 * 1024;
const FFMPEG_MAX_ARCHIVE_ENTRIES: usize = 500;
const FFMPEG_NEGATIVE_CACHE_TTL: Duration = Duration::from_secs(15);

static TOOLS_DIR: OnceLock<PathBuf> = OnceLock::new();
/// Caches `Some(path)` until invalidated, and caches `None` only for `FFMPEG_NEGATIVE_CACHE_TTL`
/// so newly installed external binaries are discovered without hammering `ffmpeg -version`.
static FFMPEG_CACHE: Mutex<Option<(Option<String>, Instant)>> = Mutex::new(None);

pub fn set_tools_dir(dir: PathBuf) {
    let _ = TOOLS_DIR.set(dir);
}

pub fn is_allowed_ffmpeg_url(url: &reqwest::Url) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    url.host_str()
        .is_some_and(|h| FFMPEG_ALLOWED_HOSTS.iter().any(|allowed| h.eq_ignore_ascii_case(allowed)))
}

fn parse_sha256_digest(raw: &str) -> Option<String> {
    let token = raw.trim().split_whitespace().next()?;
    let clean = token.to_ascii_lowercase();
    if clean.len() == 64 && clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(clean)
    } else {
        None
    }
}

fn build_ffmpeg_http_client() -> Result<reqwest::Client, String> {
    let redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("Too many redirects while downloading FFmpeg");
        }
        if !is_allowed_ffmpeg_url(attempt.url()) {
            let msg = format!(
                "Blocked redirect to untrusted FFmpeg host: {}",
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
        .map_err(|e| format!("Failed to build HTTP client: {e}"))
}

#[derive(Debug, Default)]
pub struct FfmpegDownloadState {
    /// 0 = downloading, 1 = extracting
    pub phase: AtomicU8,
    pub downloaded_bytes: AtomicU64,
    pub total_bytes: AtomicU64,
}

impl FfmpegDownloadState {
    pub fn progress_fraction(&self) -> f32 {
        let total = self.total_bytes.load(Ordering::Relaxed);
        let done = self.downloaded_bytes.load(Ordering::Relaxed);
        if self.phase.load(Ordering::Relaxed) >= 1 {
            return 1.0;
        }
        if total == 0 {
            return 0.0;
        }
        (done as f64 / total as f64).clamp(0.0, 1.0) as f32
    }

    pub fn status_label(&self) -> String {
        if self.phase.load(Ordering::Relaxed) >= 1 {
            return "Extracting ffmpeg.exe…".to_string();
        }
        let done = self.downloaded_bytes.load(Ordering::Relaxed);
        let total = self.total_bytes.load(Ordering::Relaxed);
        let done_mb = done as f64 / (1024.0 * 1024.0);
        if total > 0 {
            let total_mb = total as f64 / (1024.0 * 1024.0);
            let pct = ((done as f64 / total as f64) * 100.0).clamp(0.0, 100.0);
            format!("Downloading… {pct:.0}% ({done_mb:.1} / {total_mb:.1} MB)")
        } else {
            format!("Downloading… {done_mb:.1} MB")
        }
    }
}

struct TempCleanup {
    zip_path: PathBuf,
    extract_dir: PathBuf,
    armed: bool,
}

impl TempCleanup {
    fn new(zip_path: PathBuf, extract_dir: PathBuf) -> Self {
        Self {
            zip_path,
            extract_dir,
            armed: true,
        }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for TempCleanup {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.zip_path);
            let _ = std::fs::remove_dir_all(&self.extract_dir);
        }
    }
}

fn find_ffmpeg_in_bin(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_ffmpeg_in_bin(&path) {
                return Some(found);
            }
        } else if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("ffmpeg.exe"))
            && path
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("bin"))
        {
            return Some(path);
        }
    }
    None
}

fn is_safe_zip_entry_name(name: &str) -> bool {
    if name.is_empty() || name.contains('\0') || name.contains(':') {
        return false;
    }
    if name.starts_with('/') || name.starts_with('\\') {
        return false;
    }
    for part in name.split(['/', '\\']) {
        if part == ".." {
            return false;
        }
    }
    true
}

fn is_bin_ffmpeg_entry(name: &str) -> bool {
    let parts: Vec<&str> = name
        .split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    parts.len() >= 2
        && parts[parts.len() - 1].eq_ignore_ascii_case("ffmpeg.exe")
        && parts[parts.len() - 2].eq_ignore_ascii_case("bin")
}

/// Validates a ZIP32 archive's central directory before extraction to block zip-bombs,
/// ZIP64 ambiguity, path traversal, symlinks, and missing `*/bin/ffmpeg.exe`.
fn validate_zip_archive(zip_path: &Path) -> Result<(), String> {
    let mut file =
        std::fs::File::open(zip_path).map_err(|e| format!("Failed to inspect archive: {e}"))?;
    let file_len = file
        .metadata()
        .map_err(|e| format!("Failed to stat archive: {e}"))?
        .len();
    if file_len < 22 {
        return Err("Downloaded FFmpeg archive is too small or truncated".to_string());
    }

    let tail_len = file_len.min(65_557) as usize;
    let tail_start = file_len - tail_len as u64;
    file.seek(SeekFrom::Start(tail_start))
        .map_err(|e| format!("Failed to read archive trailer: {e}"))?;
    let mut tail = vec![0u8; tail_len];
    file.read_exact(&mut tail)
        .map_err(|e| format!("Failed to read archive trailer: {e}"))?;

    let mut eocd_rel = None;
    for i in (0..=tail_len - 22).rev() {
        if &tail[i..i + 4] == b"PK\x05\x06" {
            let comment_len = u16::from_le_bytes([tail[i + 20], tail[i + 21]]) as usize;
            if i + 22 + comment_len == tail_len {
                eocd_rel = Some(i);
                break;
            }
        }
    }
    let eocd_i = eocd_rel.ok_or_else(|| "Invalid ZIP archive (missing EOCD)".to_string())?;
    let eocd_abs = tail_start + eocd_i as u64;
    let eocd = &tail[eocd_i..eocd_i + 22];

    let disk_no = u16::from_le_bytes([eocd[4], eocd[5]]);
    let cd_disk = u16::from_le_bytes([eocd[6], eocd[7]]);
    let entries_disk = u16::from_le_bytes([eocd[8], eocd[9]]);
    let total_entries = u16::from_le_bytes([eocd[10], eocd[11]]);
    let cd_size = u32::from_le_bytes([eocd[12], eocd[13], eocd[14], eocd[15]]);
    let cd_offset = u32::from_le_bytes([eocd[16], eocd[17], eocd[18], eocd[19]]);

    if disk_no != 0 || cd_disk != 0 || entries_disk != total_entries {
        return Err("Unsupported multi-disk FFmpeg ZIP archive".to_string());
    }
    if total_entries == u16::MAX || cd_size == u32::MAX || cd_offset == u32::MAX {
        return Err("Unsupported ZIP64 FFmpeg archive".to_string());
    }
    let entry_count = usize::from(total_entries);
    if entry_count == 0 || entry_count > FFMPEG_MAX_ARCHIVE_ENTRIES {
        return Err(format!(
            "FFmpeg archive entry count ({entry_count}) exceeds safety limit ({FFMPEG_MAX_ARCHIVE_ENTRIES})"
        ));
    }
    let cd_end = u64::from(cd_offset)
        .checked_add(u64::from(cd_size))
        .ok_or_else(|| "Invalid ZIP central directory bounds".to_string())?;
    if cd_end > eocd_abs {
        return Err("Invalid ZIP central directory bounds".to_string());
    }

    file.seek(SeekFrom::Start(u64::from(cd_offset)))
        .map_err(|e| format!("Failed to seek ZIP central directory: {e}"))?;
    let mut cd = vec![0u8; cd_size as usize];
    file.read_exact(&mut cd)
        .map_err(|e| format!("Failed to read ZIP central directory: {e}"))?;

    let mut pos = 0usize;
    let mut total_uncompressed = 0u64;
    let mut found_ffmpeg = false;

    for _ in 0..entry_count {
        if pos + 46 > cd.len() || &cd[pos..pos + 4] != b"PK\x01\x02" {
            return Err("Corrupt ZIP central directory entry".to_string());
        }
        let compressed_size = u32::from_le_bytes([cd[pos + 20], cd[pos + 21], cd[pos + 22], cd[pos + 23]]);
        let uncompressed_size = u32::from_le_bytes([cd[pos + 24], cd[pos + 25], cd[pos + 26], cd[pos + 27]]);
        let name_len = u16::from_le_bytes([cd[pos + 28], cd[pos + 29]]) as usize;
        let extra_len = u16::from_le_bytes([cd[pos + 30], cd[pos + 31]]) as usize;
        let comment_len = u16::from_le_bytes([cd[pos + 32], cd[pos + 33]]) as usize;
        let external_attrs = u32::from_le_bytes([cd[pos + 38], cd[pos + 39], cd[pos + 40], cd[pos + 41]]);

        if compressed_size == u32::MAX || uncompressed_size == u32::MAX {
            return Err("Unsupported ZIP64 entry in FFmpeg archive".to_string());
        }

        let name_start = pos + 46;
        let extra_start = name_start + name_len;
        let next_pos = extra_start + extra_len + comment_len;
        if next_pos > cd.len() {
            return Err("Truncated ZIP central directory entry".to_string());
        }

        let name = std::str::from_utf8(&cd[name_start..extra_start])
            .map_err(|_| "Non-UTF-8 entry name in FFmpeg archive".to_string())?;
        if !is_safe_zip_entry_name(name) {
            return Err(format!("Unsafe entry path in FFmpeg archive: {name}"));
        }

        // Reject POSIX symlinks encoded in external attributes.
        let unix_mode = external_attrs >> 16;
        if (unix_mode & 0o170000) == 0o120000 {
            return Err(format!("Refusing symlink entry in FFmpeg archive: {name}"));
        }

        // Reject ZIP64 extended information extra field (header ID 0x0001).
        let mut ex = extra_start;
        while ex + 4 <= extra_start + extra_len {
            let id = u16::from_le_bytes([cd[ex], cd[ex + 1]]);
            let sz = u16::from_le_bytes([cd[ex + 2], cd[ex + 3]]) as usize;
            if id == 0x0001 {
                return Err("Unsupported ZIP64 extra field in FFmpeg archive".to_string());
            }
            ex = ex.saturating_add(4 + sz);
        }

        total_uncompressed = total_uncompressed
            .checked_add(u64::from(uncompressed_size))
            .ok_or_else(|| "FFmpeg archive size overflow".to_string())?;
        if total_uncompressed > FFMPEG_MAX_EXTRACT_BYTES {
            return Err(format!(
                "FFmpeg archive uncompressed size exceeds safety limit ({} MiB)",
                FFMPEG_MAX_EXTRACT_BYTES / (1024 * 1024)
            ));
        }

        if is_bin_ffmpeg_entry(name) {
            found_ffmpeg = true;
        }
        pos = next_pos;
    }

    if !found_ffmpeg {
        return Err("Archive does not contain a bin/ffmpeg.exe binary".to_string());
    }
    Ok(())
}

fn system32_executable(rel: &[&str]) -> PathBuf {
    let sys_root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let mut p = PathBuf::from(sys_root).join("System32");
    for seg in rel {
        p.push(seg);
    }
    p
}

fn sha256_file_hex(path: &Path) -> std::io::Result<String> {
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

fn replace_file_safely(staged_new: &Path, final_exe: &Path) -> Result<(), String> {
    let parent = final_exe
        .parent()
        .ok_or_else(|| "Invalid ffmpeg.exe destination path".to_string())?;
    let tmp_install = parent.join("ffmpeg.exe.new");
    let backup_old = parent.join("ffmpeg.exe.old");

    let _ = std::fs::remove_file(&tmp_install);
    if std::fs::rename(staged_new, &tmp_install).is_err() {
        std::fs::copy(staged_new, &tmp_install)
            .map_err(|e| format!("Failed to stage new ffmpeg.exe: {e}"))?;
    }

    if final_exe.exists() {
        let _ = std::fs::remove_file(&backup_old);
        std::fs::rename(final_exe, &backup_old)
            .map_err(|e| format!("Failed to back up existing ffmpeg.exe: {e}"))?;
        if let Err(e) = std::fs::rename(&tmp_install, final_exe) {
            // Restore the working binary if final move fails.
            let _ = std::fs::rename(&backup_old, final_exe);
            let _ = std::fs::remove_file(&tmp_install);
            return Err(format!("Failed to install ffmpeg.exe: {e}"));
        }
        let _ = std::fs::remove_file(&backup_old);
    } else if let Err(e) = std::fs::rename(&tmp_install, final_exe) {
        let _ = std::fs::remove_file(&tmp_install);
        return Err(format!("Failed to install ffmpeg.exe: {e}"));
    }
    Ok(())
}

async fn fetch_expected_ffmpeg_sha256(
    client: &reqwest::Client,
    cancel: &AtomicBool,
) -> Result<String, String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("Download cancelled".to_string());
    }
    let mut resp = tokio::time::timeout(
        Duration::from_secs(15),
        client.get(FFMPEG_SHA256_URL).send(),
    )
    .await
    .map_err(|_| "Timed out fetching FFmpeg SHA-256 checksum".to_string())?
    .map_err(|e| format!("Failed to fetch FFmpeg SHA-256 checksum: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "Failed to fetch FFmpeg SHA-256 checksum (HTTP {})",
            resp.status()
        ));
    }
    if resp
        .content_length()
        .is_some_and(|len| len > FFMPEG_MAX_SHA256_BYTES as u64)
    {
        return Err("FFmpeg SHA-256 response exceeded size limit".to_string());
    }

    let mut body = Vec::with_capacity(128);
    while let Some(chunk) = tokio::time::timeout(Duration::from_secs(15), resp.chunk())
        .await
        .map_err(|_| "Timed out reading FFmpeg SHA-256 checksum".to_string())?
        .map_err(|e| format!("Interrupted reading FFmpeg SHA-256 checksum: {e}"))?
    {
        if cancel.load(Ordering::Relaxed) {
            return Err("Download cancelled".to_string());
        }
        if body.len().saturating_add(chunk.len()) > FFMPEG_MAX_SHA256_BYTES {
            return Err("FFmpeg SHA-256 response exceeded size limit".to_string());
        }
        body.extend_from_slice(&chunk);
    }

    let text = std::str::from_utf8(&body)
        .map_err(|_| "FFmpeg SHA-256 checksum was not valid UTF-8".to_string())?;
    parse_sha256_digest(text)
        .ok_or_else(|| "FFmpeg SHA-256 checksum could not be parsed".to_string())
}

pub async fn download_ffmpeg(
    dest_dir: PathBuf,
    progress: Arc<FfmpegDownloadState>,
) -> Result<PathBuf, String> {
    download_ffmpeg_cancellable(dest_dir, progress, Arc::new(AtomicBool::new(false))).await
}

pub async fn download_ffmpeg_cancellable(
    dest_dir: PathBuf,
    progress: Arc<FfmpegDownloadState>,
    cancel: Arc<AtomicBool>,
) -> Result<PathBuf, String> {
    let client = build_ffmpeg_http_client()?;

    tokio::fs::create_dir_all(&dest_dir)
        .await
        .map_err(|e| format!("Failed to create tools directory: {e}"))?;

    let zip_path = dest_dir.join("ffmpeg-download.zip");
    let extract_dir = dest_dir.join("ffmpeg-extract");
    let final_exe = dest_dir.join("ffmpeg.exe");

    // Pre-blocking cleanup guard; disarmed as soon as ownership transfers to `spawn_blocking`
    // so task cancellation never deletes files out from under active extraction.
    let mut pre_cleanup = TempCleanup::new(zip_path.clone(), extract_dir.clone());

    let expected_sha = fetch_expected_ffmpeg_sha256(&client, &cancel).await?;

    let mut resp = tokio::time::timeout(
        Duration::from_secs(15),
        client.get(FFMPEG_DOWNLOAD_URL).send(),
    )
    .await
    .map_err(|_| "Download request timed out while connecting".to_string())?
    .map_err(|e| format!("Download request failed: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Server returned HTTP {}", resp.status()));
    }

    if let Some(len) = resp.content_length() {
        if len > FFMPEG_MAX_DOWNLOAD_BYTES {
            return Err(format!(
                "FFmpeg download exceeds safety limit ({} MiB)",
                FFMPEG_MAX_DOWNLOAD_BYTES / (1024 * 1024)
            ));
        }
        progress.total_bytes.store(len, Ordering::Relaxed);
    }

    let mut file = tokio::fs::File::create(&zip_path)
        .await
        .map_err(|e| format!("Failed to create temp zip: {e}"))?;
    let mut hasher = Sha256::new();

    let mut downloaded = 0u64;
    while let Some(chunk) = tokio::time::timeout(Duration::from_secs(30), resp.chunk())
        .await
        .map_err(|_| "Download stalled (no data for 30 seconds)".to_string())?
        .map_err(|e| format!("Download interrupted: {e}"))?
    {
        if cancel.load(Ordering::Relaxed) {
            return Err("Download cancelled".to_string());
        }
        downloaded = downloaded
            .checked_add(chunk.len() as u64)
            .ok_or_else(|| "Download size overflow".to_string())?;
        if downloaded > FFMPEG_MAX_DOWNLOAD_BYTES {
            return Err(format!(
                "FFmpeg download exceeded safety limit ({} MiB)",
                FFMPEG_MAX_DOWNLOAD_BYTES / (1024 * 1024)
            ));
        }
        hasher.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Failed to write download: {e}"))?;
        progress
            .downloaded_bytes
            .store(downloaded, Ordering::Relaxed);
    }
    file.flush()
        .await
        .map_err(|e| format!("Failed to flush download: {e}"))?;
    drop(file);

    if cancel.load(Ordering::Relaxed) {
        return Err("Download cancelled".to_string());
    }

    let actual_sha = hex::encode(hasher.finalize());
    if !actual_sha.eq_ignore_ascii_case(&expected_sha) {
        error!(
            "FFmpeg SHA-256 verification failed (expected {expected_sha}, got {actual_sha})"
        );
        return Err("Downloaded FFmpeg failed SHA-256 integrity verification".to_string());
    }
    info!("FFmpeg archive SHA-256 verified ({actual_sha})");

    progress.phase.store(1, Ordering::Relaxed);

    pre_cleanup.disarm();
    let zip_for_extract = zip_path;
    let extract_for_task = extract_dir;
    let final_for_task = final_exe;
    let cancel_for_task = cancel;
    let installed = tokio::task::spawn_blocking(move || -> Result<PathBuf, String> {
        let _cleanup = TempCleanup::new(zip_for_extract.clone(), extract_for_task.clone());

        if cancel_for_task.load(Ordering::Relaxed) {
            return Err("Download cancelled".to_string());
        }

        // Re-verify digest on disk and validate archive central directory before extraction.
        let disk_sha = sha256_file_hex(&zip_for_extract)
            .map_err(|e| format!("Failed to verify downloaded FFmpeg archive: {e}"))?;
        if !disk_sha.eq_ignore_ascii_case(&expected_sha) {
            error!(
                "FFmpeg archive changed on disk before extraction (expected {expected_sha}, got {disk_sha})"
            );
            return Err("Downloaded FFmpeg failed SHA-256 integrity verification".to_string());
        }
        validate_zip_archive(&zip_for_extract)?;

        if cancel_for_task.load(Ordering::Relaxed) {
            return Err("Download cancelled".to_string());
        }

        let _ = std::fs::remove_dir_all(&extract_for_task);
        std::fs::create_dir_all(&extract_for_task)
            .map_err(|e| format!("Failed to prepare extraction folder: {e}"))?;

        let tar_exe = system32_executable(&["tar.exe"]);
        let tar_ok = Command::new(&tar_exe)
            .args([
                "-xf",
                &zip_for_extract.to_string_lossy(),
                "-C",
                &extract_for_task.to_string_lossy(),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());

        if !tar_ok {
            if cancel_for_task.load(Ordering::Relaxed) {
                return Err("Download cancelled".to_string());
            }
            let ps_exe = system32_executable(&["WindowsPowerShell", "v1.0", "powershell.exe"]);
            // Pass paths through environment variables to avoid PowerShell quoting/injection bugs
            // (including Unicode curly single quotes).
            let ps_ok = Command::new(&ps_exe)
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-Command",
                    "Expand-Archive -LiteralPath $env:RYTM_ZIP -DestinationPath $env:RYTM_DEST -Force",
                ])
                .env("RYTM_ZIP", &zip_for_extract)
                .env("RYTM_DEST", &extract_for_task)
                .creation_flags(CREATE_NO_WINDOW)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if !ps_ok {
                return Err("Failed to extract FFmpeg archive".to_string());
            }
        }

        if cancel_for_task.load(Ordering::Relaxed) {
            return Err("Download cancelled".to_string());
        }

        let found = find_ffmpeg_in_bin(&extract_for_task).ok_or_else(|| {
            "bin/ffmpeg.exe was not found inside the downloaded archive".to_string()
        })?;

        replace_file_safely(&found, &final_for_task)?;
        Ok(final_for_task)
    })
    .await
    .map_err(|e| format!("Extraction task failed: {e}"))??;

    VideoPlayer::invalidate_ffmpeg_cache();
    Ok(installed)
}

/// Crisp 16:9 music-video resolution (fits Now Playing & Zen cleanly with zero crop).
const VIDEO_W: u32 = 768;
const VIDEO_H: u32 = 432;
const FRAME_BYTES: usize = (VIDEO_W * VIDEO_H * 4) as usize;
const VIDEO_FPS: &str = "24";
const VIDEO_FPS_F64: f64 = 24.0;

pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

fn clamp_playback_speed(speed: f32) -> f32 {
    if speed.is_finite() {
        speed.clamp(0.25, 4.0)
    } else {
        1.0
    }
}

fn sanitize_user_agent(ua: Option<String>) -> Option<String> {
    ua.and_then(|s| {
        let trimmed = s.trim();
        if trimmed.is_empty() || trimmed.len() > 512 || trimmed.chars().any(|c| c.is_control()) {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

fn build_ffmpeg_args(
    url: &str,
    start_ms: u64,
    user_agent: Option<&str>,
    playback_speed: f32,
    use_readrate: bool,
) -> Vec<String> {
    let mut args = vec![
        "-hide_banner".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-nostdin".to_string(),
        "-protocol_whitelist".to_string(),
        "https,tls,tcp".to_string(),
        "-reconnect".to_string(),
        "1".to_string(),
        "-reconnect_streamed".to_string(),
        "1".to_string(),
        "-reconnect_delay_max".to_string(),
        "5".to_string(),
    ];
    if let Some(ua) = user_agent {
        args.push("-user_agent".to_string());
        args.push(ua.to_string());
    }
    let speed_is_normal = (playback_speed - 1.0).abs() < 0.01;
    if speed_is_normal {
        args.push("-re".to_string());
    } else if use_readrate {
        args.push("-readrate".to_string());
        args.push(format!("{playback_speed:.2}"));
    }
    args.push("-ss".to_string());
    args.push(format!("{:.3}", start_ms as f64 / 1000.0));
    args.push("-i".to_string());
    args.push(url.to_string());
    args.push("-an".to_string());
    let vf = if speed_is_normal {
        format!(
            "scale={VIDEO_W}:{VIDEO_H}:force_original_aspect_ratio=decrease,format=rgba,pad={VIDEO_W}:{VIDEO_H}:(ow-iw)/2:(oh-ih)/2:color=black@0.0"
        )
    } else {
        format!(
            "setpts=PTS/{playback_speed:.4},scale={VIDEO_W}:{VIDEO_H}:force_original_aspect_ratio=decrease,format=rgba,pad={VIDEO_W}:{VIDEO_H}:(ow-iw)/2:(oh-ih)/2:color=black@0.0"
        )
    };
    args.push("-vf".to_string());
    args.push(vf);
    args.push("-r".to_string());
    args.push(VIDEO_FPS.to_string());
    args.push("-f".to_string());
    args.push("rawvideo".to_string());
    args.push("-pix_fmt".to_string());
    args.push("rgba".to_string());
    args.push("-".to_string());
    args
}

/// Lightweight FFmpeg-backed video frame decoder that runs silently in the background,
/// decodes raw RGBA frames at 24 fps synced with `-ss <start_ms>`, and exposes the latest
/// frame lock-free to the Iced UI without spawning any visible console window.
pub struct VideoPlayer {
    #[allow(dead_code)]
    pub video_id: String,
    start_ms: u64,
    playback_speed: f32,
    stop: Arc<AtomicBool>,
    exited: Arc<AtomicBool>,
    decoded_any: Arc<AtomicBool>,
    frames_decoded: Arc<AtomicU64>,
    child: Arc<Mutex<Option<Child>>>,
    latest: Arc<Mutex<Option<VideoFrame>>>,
}

impl VideoPlayer {
    /// Invalidates the cached `ffmpeg` lookup so newly installed binaries are picked up.
    pub fn invalidate_ffmpeg_cache() {
        let mut cache = FFMPEG_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        *cache = None;
    }

    /// Checks whether `ffmpeg` is available in RustyYTMusic's managed tools dir,
    /// on `PATH`, or via the standard WinGet link. Positive hits are cached until
    /// invalidated; missing results expire after `FFMPEG_NEGATIVE_CACHE_TTL`.
    pub fn find_ffmpeg() -> Option<String> {
        {
            let cache = FFMPEG_CACHE.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((cached, checked_at)) = cache.as_ref() {
                if cached.is_some() || checked_at.elapsed() < FFMPEG_NEGATIVE_CACHE_TTL {
                    return cached.clone();
                }
            }
        }
        let found = Self::probe_ffmpeg();
        let mut cache = FFMPEG_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        *cache = Some((found.clone(), Instant::now()));
        found
    }

    fn probe_ffmpeg() -> Option<String> {
        if let Some(dir) = TOOLS_DIR.get() {
            let managed = dir.join("ffmpeg.exe");
            if managed.exists() {
                return Some(managed.to_string_lossy().into_owned());
            }
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let p = format!(r"{local}\Microsoft\WinGet\Links\ffmpeg.exe");
            if Path::new(&p).exists() {
                return Some(p);
            }
        }
        if let Ok(st) = Command::new("ffmpeg")
            .arg("-version")
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            if st.success() {
                return Some("ffmpeg".to_string());
            }
        }
        None
    }

    pub fn spawn(video_id: String, url: String, start_ms: u64) -> Option<Self> {
        Self::spawn_with_opts(video_id, url, start_ms, None, 1.0)
    }

    pub fn spawn_with_opts(
        video_id: String,
        url: String,
        start_ms: u64,
        user_agent: Option<String>,
        playback_speed: f32,
    ) -> Option<Self> {
        if !rytm_innertube::is_valid_stream_url(&url) {
            warn!("Rejected unsafe or non-HTTPS video stream URL for {video_id}");
            return None;
        }
        let ffmpeg_bin = Self::find_ffmpeg()?;
        let ua = sanitize_user_agent(user_agent);
        let speed = clamp_playback_speed(playback_speed);
        let speed_is_normal = (speed - 1.0).abs() < 0.01;

        let stop = Arc::new(AtomicBool::new(false));
        let exited = Arc::new(AtomicBool::new(false));
        let decoded_any = Arc::new(AtomicBool::new(false));
        let frames_decoded = Arc::new(AtomicU64::new(0));
        let child_slot: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
        let latest: Arc<Mutex<Option<VideoFrame>>> = Arc::new(Mutex::new(None));

        let stop_bg = stop.clone();
        let exited_bg = exited.clone();
        let decoded_bg = decoded_any.clone();
        let frames_bg = frames_decoded.clone();
        let child_bg = child_slot.clone();
        let latest_bg = latest.clone();
        let vid_log = video_id.clone();

        thread::Builder::new()
            .name("rytm-video-player".into())
            .spawn(move || {
                // On non-1.0 speeds try `-readrate` (FFmpeg 5.1+); if ffmpeg exits before decoding
                // a frame (e.g. older build without `-readrate`), fall back once to `setpts` + `-r`.
                let attempts: &[bool] = if speed_is_normal { &[false] } else { &[true, false] };
                for (attempt_idx, &use_readrate) in attempts.iter().enumerate() {
                    if stop_bg.load(Ordering::Relaxed) {
                        break;
                    }
                    let args = build_ffmpeg_args(&url, start_ms, ua.as_deref(), speed, use_readrate);
                    let mut cmd = Command::new(&ffmpeg_bin);
                    cmd.args(&args)
                        .stdout(Stdio::piped())
                        .stderr(Stdio::null())
                        .creation_flags(CREATE_NO_WINDOW);

                    let mut child: Child = match cmd.spawn() {
                        Ok(c) => c,
                        Err(e) => {
                            warn!("Failed to spawn ffmpeg for video {vid_log}: {e}");
                            break;
                        }
                    };
                    info!(
                        "Started video stream for {vid_log} at {:.3}s ({VIDEO_W}x{VIDEO_H}@{VIDEO_FPS}fps, speed={speed:.2}x, readrate={use_readrate})",
                        start_ms as f64 / 1000.0
                    );

                    let stdout_opt = child.stdout.take();
                    if let Ok(mut guard) = child_bg.lock() {
                        *guard = Some(child);
                    }

                    // If `drop` already raced ahead before we stored `child`, kill immediately.
                    if stop_bg.load(Ordering::Relaxed) {
                        if let Ok(mut guard) = child_bg.lock() {
                            if let Some(mut c) = guard.take() {
                                let _ = c.kill();
                                let _ = c.wait();
                            }
                        }
                        break;
                    }

                    if let Some(mut stdout) = stdout_opt {
                        // Double-buffer swap reuses the unconsumed frame buffer in-place.
                        let mut buf = vec![0u8; FRAME_BYTES];
                        while !stop_bg.load(Ordering::Relaxed) {
                            if stdout.read_exact(&mut buf).is_err() {
                                break;
                            }
                            decoded_bg.store(true, Ordering::Relaxed);
                            frames_bg.fetch_add(1, Ordering::Relaxed);
                            if let Ok(mut guard) = latest_bg.lock() {
                                if let Some(prev) = guard.as_mut() {
                                    if prev.rgba.len() != FRAME_BYTES {
                                        prev.rgba.resize(FRAME_BYTES, 0);
                                    }
                                    std::mem::swap(&mut buf, &mut prev.rgba);
                                } else {
                                    let ready = std::mem::replace(&mut buf, vec![0u8; FRAME_BYTES]);
                                    *guard = Some(VideoFrame {
                                        width: VIDEO_W,
                                        height: VIDEO_H,
                                        rgba: ready,
                                    });
                                }
                            }
                        }
                    }

                    let exit_ok = if let Ok(mut guard) = child_bg.lock() {
                        if let Some(mut c) = guard.take() {
                            let _ = c.kill();
                            c.wait().is_ok_and(|s| s.success())
                        } else {
                            false
                        }
                    } else {
                        false
                    };

                    if stop_bg.load(Ordering::Relaxed)
                        || decoded_bg.load(Ordering::Relaxed)
                        || exit_ok
                        || attempt_idx + 1 >= attempts.len()
                    {
                        break;
                    }
                    warn!(
                        "FFmpeg exited before first frame with -readrate for {vid_log}; retrying with setpts + -r {VIDEO_FPS}"
                    );
                }
                exited_bg.store(true, Ordering::Relaxed);
                info!("Stopped video stream for {vid_log}");
            })
            .ok()?;

        Some(Self {
            video_id,
            start_ms,
            playback_speed: speed,
            stop,
            exited,
            decoded_any,
            frames_decoded,
            child: child_slot,
            latest,
        })
    }

    pub fn take_latest_frame(&self) -> Option<VideoFrame> {
        self.latest.lock().ok().and_then(|mut g| g.take())
    }

    pub fn has_exited(&self) -> bool {
        self.exited.load(Ordering::Relaxed)
    }

    pub fn decoded_any_frame(&self) -> bool {
        self.decoded_any.load(Ordering::Relaxed)
    }

    pub fn frames_decoded(&self) -> u64 {
        self.frames_decoded.load(Ordering::Relaxed)
    }

    pub fn start_ms(&self) -> u64 {
        self.start_ms
    }

    /// Estimated current media timestamp (`start_ms + decoded_frames / 24fps * playback_speed`)
    /// so the caller can detect A/V drift against audio `position_ms` and resync.
    pub fn elapsed_video_ms(&self) -> u64 {
        let frames = self.frames_decoded.load(Ordering::Relaxed);
        let decoded_ms = (frames as f64 * (1000.0 / VIDEO_FPS_F64) * self.playback_speed as f64)
            .round()
            .max(0.0) as u64;
        self.start_ms.saturating_add(decoded_ms)
    }
}

impl Drop for VideoPlayer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Kill ffmpeg immediately so stdout.read_exact unblocks at once; leave wait()
        // to the background thread so dropping on the UI thread can never hang.
        if let Ok(mut guard) = self.child.lock() {
            if let Some(c) = guard.as_mut() {
                let _ = c.kill();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffmpeg_url_allowlist_checks_scheme_and_host() {
        assert!(is_allowed_ffmpeg_url(
            &reqwest::Url::parse("https://www.gyan.dev/ffmpeg/builds/ffmpeg.zip").unwrap()
        ));
        assert!(is_allowed_ffmpeg_url(
            &reqwest::Url::parse("https://OBJECTS.githubusercontent.com/asset.zip").unwrap()
        ));
        assert!(!is_allowed_ffmpeg_url(
            &reqwest::Url::parse("http://www.gyan.dev/ffmpeg/builds/ffmpeg.zip").unwrap()
        ));
        assert!(!is_allowed_ffmpeg_url(
            &reqwest::Url::parse("https://evil.example/ffmpeg.zip").unwrap()
        ));
    }

    #[test]
    fn zip_entry_safety_checks() {
        assert!(is_safe_zip_entry_name("ffmpeg-7.1/bin/ffmpeg.exe"));
        assert!(is_bin_ffmpeg_entry("ffmpeg-7.1/bin/ffmpeg.exe"));
        assert!(!is_bin_ffmpeg_entry("ffmpeg-7.1/ffmpeg.exe"));
        assert!(!is_safe_zip_entry_name("../evil/bin/ffmpeg.exe"));
        assert!(!is_safe_zip_entry_name("/abs/bin/ffmpeg.exe"));
        assert!(!is_safe_zip_entry_name("C:/bin/ffmpeg.exe"));
        assert!(!is_safe_zip_entry_name("ffmpeg.exe:ads.exe"));
    }

    #[test]
    fn ffmpeg_args_place_whitelist_before_input() {
        let args = build_ffmpeg_args("https://rr1.googlevideo.com/v", 12_500, Some("TestUA/1"), 1.5, true);
        let i_idx = args.iter().position(|a| a == "-i").unwrap();
        let wl_idx = args.iter().position(|a| a == "-protocol_whitelist").unwrap();
        let ua_idx = args.iter().position(|a| a == "-user_agent").unwrap();
        let rr_idx = args.iter().position(|a| a == "-readrate").unwrap();
        assert!(wl_idx < i_idx);
        assert!(ua_idx < i_idx);
        assert!(rr_idx < i_idx);
        assert!(args.iter().any(|a| a == "-nostdin"));
        assert!(args.iter().any(|a| a.contains("setpts=PTS/1.5000")));
        assert!(!args.iter().any(|a| a == "-re"));
    }

    #[test]
    fn spawn_rejects_invalid_stream_urls() {
        assert!(VideoPlayer::spawn("vid1".into(), "-f lavfi".into(), 0).is_none());
        assert!(VideoPlayer::spawn("vid1".into(), "file:///C:/secret.mp4".into(), 0).is_none());
        assert!(VideoPlayer::spawn("vid1".into(), "http://example.com/v.mp4".into(), 0).is_none());
    }
}
