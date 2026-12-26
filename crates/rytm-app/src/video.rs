use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering},
};
use std::thread;
use std::time::Duration;
use tracing::{info, warn};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const FFMPEG_DOWNLOAD_URL: &str =
    "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip";

static TOOLS_DIR: OnceLock<PathBuf> = OnceLock::new();
static FFMPEG_CACHE: Mutex<Option<Option<String>>> = Mutex::new(None);

pub fn set_tools_dir(dir: PathBuf) {
    let _ = TOOLS_DIR.set(dir);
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

fn find_file_recursive(dir: &Path, target_name: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_file_recursive(&path, target_name) {
                return Some(found);
            }
        } else if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(target_name))
        {
            return Some(path);
        }
    }
    None
}

pub async fn download_ffmpeg(
    dest_dir: PathBuf,
    progress: Arc<FfmpegDownloadState>,
) -> Result<PathBuf, String> {
    use tokio::io::AsyncWriteExt;

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .user_agent(concat!("RustyYTMusic/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("Failed to build HTTP client: {e}"))?;

    tokio::fs::create_dir_all(&dest_dir)
        .await
        .map_err(|e| format!("Failed to create tools directory: {e}"))?;

    let zip_path = dest_dir.join("ffmpeg-download.zip");
    let extract_dir = dest_dir.join("ffmpeg-extract");
    let final_exe = dest_dir.join("ffmpeg.exe");

    // Keep download cleanup on all exit paths (including early errors/cancellations).
    struct TempCleanup(PathBuf, PathBuf);
    impl Drop for TempCleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }
    let _cleanup = TempCleanup(zip_path.clone(), extract_dir.clone());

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
        progress.total_bytes.store(len, Ordering::Relaxed);
    }

    let mut file = tokio::fs::File::create(&zip_path)
        .await
        .map_err(|e| format!("Failed to create temp zip: {e}"))?;

    let mut downloaded = 0u64;
    while let Some(chunk) = tokio::time::timeout(Duration::from_secs(30), resp.chunk())
        .await
        .map_err(|_| "Download stalled (no data for 30 seconds)".to_string())?
        .map_err(|e| format!("Download interrupted: {e}"))?
    {
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("Failed to write download: {e}"))?;
        downloaded += chunk.len() as u64;
        progress
            .downloaded_bytes
            .store(downloaded, Ordering::Relaxed);
    }
    file.flush()
        .await
        .map_err(|e| format!("Failed to flush download: {e}"))?;
    drop(file);

    progress.phase.store(1, Ordering::Relaxed);

    let zip_for_extract = zip_path.clone();
    let extract_for_task = extract_dir.clone();
    let final_for_task = final_exe.clone();
    tokio::task::spawn_blocking(move || -> Result<PathBuf, String> {
        let _ = std::fs::remove_dir_all(&extract_for_task);
        std::fs::create_dir_all(&extract_for_task)
            .map_err(|e| format!("Failed to prepare extraction folder: {e}"))?;

        let tar_ok = Command::new("tar")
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
            let ps_cmd = format!(
                "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                zip_for_extract.to_string_lossy().replace('\'', "''"),
                extract_for_task.to_string_lossy().replace('\'', "''"),
            );
            let ps_ok = Command::new("powershell")
                .args(["-NoProfile", "-Command", &ps_cmd])
                .creation_flags(CREATE_NO_WINDOW)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if !ps_ok {
                return Err("Failed to extract FFmpeg archive".to_string());
            }
        }

        let found = find_file_recursive(&extract_for_task, "ffmpeg.exe")
            .ok_or_else(|| "ffmpeg.exe was not found inside the downloaded archive".to_string())?;

        if final_for_task.exists() {
            let _ = std::fs::remove_file(&final_for_task);
        }
        if std::fs::rename(&found, &final_for_task).is_err() {
            std::fs::copy(&found, &final_for_task)
                .map_err(|e| format!("Failed to install ffmpeg.exe: {e}"))?;
        }

        let _ = std::fs::remove_file(&zip_for_extract);
        let _ = std::fs::remove_dir_all(&extract_for_task);
        Ok(final_for_task)
    })
    .await
    .map_err(|e| format!("Extraction task failed: {e}"))?
}
/// Crisp 16:9 music-video resolution (fits Now Playing & Zen cleanly with zero crop).
const VIDEO_W: u32 = 768;
const VIDEO_H: u32 = 432;
const FRAME_BYTES: usize = (VIDEO_W * VIDEO_H * 4) as usize;
const VIDEO_FPS: &str = "24";

pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Lightweight FFmpeg-backed video frame decoder that runs silently in the background,
/// decodes raw RGBA frames at 24 fps synced with `-ss <start_ms>`, and exposes the latest
/// frame lock-free to the Iced UI without spawning any visible console window.
pub struct VideoPlayer {
    #[allow(dead_code)]
    pub video_id: String,
    stop: Arc<AtomicBool>,
    exited: Arc<AtomicBool>,
    decoded_any: Arc<AtomicBool>,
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
    /// on `PATH`, or via the standard WinGet link. Cached in-memory to avoid
    /// spawning `ffmpeg -version` synchronously on the UI thread repeatedly.
    pub fn find_ffmpeg() -> Option<String> {
        {
            let cache = FFMPEG_CACHE.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(cached) = cache.as_ref() {
                return cached.clone();
            }
        }
        let found = Self::probe_ffmpeg();
        let mut cache = FFMPEG_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        *cache = Some(found.clone());
        found
    }

    fn probe_ffmpeg() -> Option<String> {
        if let Some(dir) = TOOLS_DIR.get() {
            let managed = dir.join("ffmpeg.exe");
            if managed.exists() {
                return Some(managed.to_string_lossy().into_owned());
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
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let p = format!(r"{local}\Microsoft\WinGet\Links\ffmpeg.exe");
            if std::path::Path::new(&p).exists() {
                return Some(p);
            }
        }
        None
    }

    pub fn spawn(video_id: String, url: String, start_ms: u64) -> Option<Self> {
        let ffmpeg_bin = Self::find_ffmpeg()?;
        let stop = Arc::new(AtomicBool::new(false));
        let exited = Arc::new(AtomicBool::new(false));
        let decoded_any = Arc::new(AtomicBool::new(false));
        let child_slot: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
        let latest: Arc<Mutex<Option<VideoFrame>>> = Arc::new(Mutex::new(None));

        let stop_bg = stop.clone();
        let exited_bg = exited.clone();
        let decoded_bg = decoded_any.clone();
        let child_bg = child_slot.clone();
        let latest_bg = latest.clone();
        let vid_log = video_id.clone();

        thread::Builder::new()
            .name("rytm-video-player".into())
            .spawn(move || {
                let start_secs = format!("{:.3}", start_ms as f64 / 1000.0);
                let vf = format!(
                    "scale={VIDEO_W}:{VIDEO_H}:force_original_aspect_ratio=decrease,format=rgba,pad={VIDEO_W}:{VIDEO_H}:(ow-iw)/2:(oh-ih)/2:color=black@0.0"
                );
                let mut cmd = Command::new(&ffmpeg_bin);
                cmd.args([
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-re",
                    "-ss",
                    &start_secs,
                    "-i",
                    &url,
                    "-an",
                    "-vf",
                    &vf,
                    "-r",
                    VIDEO_FPS,
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "rgba",
                    "-",
                ])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW);

                let mut child: Child = match cmd.spawn() {
                    Ok(c) => c,
                    Err(e) => {
                        warn!("Failed to spawn ffmpeg for video {vid_log}: {e}");
                        exited_bg.store(true, Ordering::Relaxed);
                        return;
                    }
                };
                info!("Started video stream for {vid_log} at {start_secs}s ({VIDEO_W}x{VIDEO_H}@{VIDEO_FPS}fps)");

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
                    exited_bg.store(true, Ordering::Relaxed);
                    return;
                }

                if let Some(mut stdout) = stdout_opt {
                    // Double-buffer swap reuses the unconsumed frame buffer in-place (0 allocations on slow UI).
                    let mut buf = vec![0u8; FRAME_BYTES];
                    while !stop_bg.load(Ordering::Relaxed) {
                        if stdout.read_exact(&mut buf).is_err() {
                            break;
                        }
                        decoded_bg.store(true, Ordering::Relaxed);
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

                if let Ok(mut guard) = child_bg.lock() {
                    if let Some(mut c) = guard.take() {
                        let _ = c.kill();
                        let _ = c.wait();
                    }
                }
                exited_bg.store(true, Ordering::Relaxed);
                info!("Stopped video stream for {vid_log}");
            })
            .ok()?;

        Some(Self {
            video_id,
            stop,
            exited,
            decoded_any,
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
