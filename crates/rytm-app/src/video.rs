use std::io::Read;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use tracing::{info, warn};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Crisp 16:9 music-video preview resolution (fits Now Playing & Zen smoothly at tiny CPU cost).
const VIDEO_W: u32 = 512;
const VIDEO_H: u32 = 288;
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
    latest: Arc<Mutex<Option<VideoFrame>>>,
}

impl VideoPlayer {
    /// Checks whether `ffmpeg` is available on `PATH` or via standard WinGet link.
    pub fn find_ffmpeg() -> Option<String> {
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
        let latest = Arc::new(Mutex::new(None));
        let stop_bg = stop.clone();
        let latest_bg = latest.clone();
        let vid_log = video_id.clone();

        thread::Builder::new()
            .name("rytm-video-player".into())
            .spawn(move || {
                let start_secs = format!("{:.3}", start_ms as f64 / 1000.0);
                let vf = format!(
                    "scale={VIDEO_W}:{VIDEO_H}:force_original_aspect_ratio=increase,crop={VIDEO_W}:{VIDEO_H}"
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
                        return;
                    }
                };
                info!("Started video stream for {vid_log} at {start_secs}s ({VIDEO_W}x{VIDEO_H}@{VIDEO_FPS}fps)");

                if let Some(mut stdout) = child.stdout.take() {
                    let mut buf = vec![0u8; FRAME_BYTES];
                    while !stop_bg.load(Ordering::Relaxed) {
                        if let Err(_) = stdout.read_exact(&mut buf) {
                            break;
                        }
                        if let Ok(mut guard) = latest_bg.lock() {
                            *guard = Some(VideoFrame {
                                width: VIDEO_W,
                                height: VIDEO_H,
                                rgba: buf.clone(),
                            });
                        }
                    }
                }

                let _ = child.kill();
                let _ = child.wait();
                info!("Stopped video stream for {vid_log}");
            })
            .ok()?;

        Some(Self {
            video_id,
            stop,
            latest,
        })
    }

    pub fn take_latest_frame(&self) -> Option<VideoFrame> {
        self.latest.lock().ok().and_then(|mut g| g.take())
    }
}

impl Drop for VideoPlayer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
