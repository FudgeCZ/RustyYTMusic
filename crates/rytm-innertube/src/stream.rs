use crate::client::{ClientProfile, InnertubeClient};
use anyhow::{Context, Result};
use rytm_core::AudioQuality;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::task::JoinSet;
use tracing::{info, warn};

const YTDLP_WIN_RELEASE_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";

const STREAM_CACHE_TTL: Duration = Duration::from_secs(20 * 60);

#[derive(Debug, Clone)]
pub struct ResolvedStream {
    pub url: String,
    pub mime_type: String,
    pub bitrate: u64,
    pub content_length: Option<u64>,
    pub duration_ms: u64,
    pub loudness_db: Option<f32>,
    pub source_client: String,
    pub user_agent: Option<String>,
}

#[derive(Clone)]
pub struct StreamResolver {
    client: InnertubeClient,
    yt_dlp_path: PathBuf,
    allow_yt_dlp: bool,
    url_cache: Arc<Mutex<HashMap<(String, u8), (ResolvedStream, Instant)>>>,
    yt_dlp_dl_lock: Arc<tokio::sync::Mutex<()>>,
}

impl StreamResolver {
    pub fn new(client: InnertubeClient, yt_dlp_path: PathBuf, allow_yt_dlp: bool) -> Self {
        Self {
            client,
            yt_dlp_path,
            allow_yt_dlp,
            url_cache: Arc::new(Mutex::new(HashMap::new())),
            yt_dlp_dl_lock: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    pub fn set_allow_yt_dlp(&mut self, allow: bool) {
        self.allow_yt_dlp = allow;
    }

    /// Evicts a cached stream URL (e.g. after a mid-song HTTP drop/403) so the next resolve fetches a fresh URL.
    pub fn invalidate(&self, video_id: &str, quality: AudioQuality) {
        let cache_key = (video_id.to_string(), Self::quality_key(quality));
        if let Ok(mut guard) = self.url_cache.lock() {
            guard.remove(&cache_key);
        }
    }

    fn cache_insert(&self, cache_key: (String, u8), stream: ResolvedStream) {
        if let Ok(mut guard) = self.url_cache.lock() {
            guard.retain(|_, (_, ts)| ts.elapsed() < STREAM_CACHE_TTL);
            guard.insert(cache_key, (stream, Instant::now()));
        }
    }

    /// Resolves directly via `yt-dlp` when available (used on mid-song 403/1MB-cutoff reconnects
    /// so playback resumes cleanly instead of hitting the same Innertube client cutoff twice).
    pub async fn resolve_prefer_yt_dlp(
        &self,
        video_id: &str,
        quality: AudioQuality,
    ) -> Result<ResolvedStream> {
        self.invalidate(video_id, quality);
        if self.allow_yt_dlp {
            match self.resolve_via_yt_dlp(video_id, quality).await {
                Ok(stream) => {
                    let cache_key = (video_id.to_string(), Self::quality_key(quality));
                    self.cache_insert(cache_key, stream.clone());
                    info!(
                        "Resolved reconnect stream for {video_id} via yt-dlp ({} bps)",
                        stream.bitrate
                    );
                    return Ok(stream);
                }
                Err(e) => warn!("yt-dlp reconnect failed for {video_id}, falling back to Innertube: {e}"),
            }
        }
        self.resolve(video_id, quality).await
    }

    fn quality_key(quality: AudioQuality) -> u8 {
        match quality {
            AudioQuality::Low => 0,
            AudioQuality::Medium => 1,
            AudioQuality::High => 2,
        }
    }

    /// Resolves a directly playable audio stream (preferring M4A/AAC for pure-Rust symphonia decoding).
    /// Checks the 20-minute in-memory URL cache first, then races direct Innertube clients in parallel
    /// (ANDROID_VR, IOS, TV_EMBEDDED) returning the first verified working stream immediately.
    pub async fn resolve(&self, video_id: &str, quality: AudioQuality) -> Result<ResolvedStream> {
        let cache_key = (video_id.to_string(), Self::quality_key(quality));
        if let Ok(guard) = self.url_cache.lock() {
            if let Some((cached, ts)) = guard.get(&cache_key) {
                if ts.elapsed() < STREAM_CACHE_TTL {
                    info!("Resolved cached stream URL for {video_id} ({})", cached.source_client);
                    return Ok(cached.clone());
                }
            }
        }

        let mut last_err = None;

        // 1. Parallel race across fast direct-URL Innertube clients.
        let mut set = JoinSet::new();
        for (profile, use_auth) in [
            (ClientProfile::AndroidVr, false),
            (ClientProfile::Ios, false),
            (ClientProfile::TvEmbedded, false),
        ] {
            let this = self.clone();
            let vid = video_id.to_string();
            set.spawn(async move {
                match this.resolve_via_innertube(&vid, quality, profile, use_auth).await {
                    Ok(stream) => {
                        if this.verify_stream_accessible(&stream).await {
                            Ok(stream)
                        } else {
                            Err(anyhow::anyhow!(
                                "Innertube stream ({}) blocked past initial chunk (HTTP 403)",
                                stream.source_client
                            ))
                        }
                    }
                    Err(e) => Err(e),
                }
            });
        }

        while let Some(res) = set.join_next().await {
            match res {
                Ok(Ok(stream)) => {
                    // Abort remaining slower requests immediately.
                    set.abort_all();
                    info!(
                        "Resolved verified audio for {video_id} via {} ({} bps, {}) [parallel race]",
                        stream.source_client, stream.bitrate, stream.mime_type
                    );
                    self.cache_insert(cache_key, stream.clone());
                    return Ok(stream);
                }
                Ok(Err(e)) => {
                    warn!("Innertube race branch failed for {video_id}: {e}");
                    last_err = Some(e);
                }
                Err(e) => {
                    last_err = Some(anyhow::anyhow!("Stream resolver task failed: {e}"));
                }
            }
        }

        // 2. Secondary fallback: ANDROID_MUSIC (auth then anon)
        for use_auth in [self.client.is_authenticated(), false] {
            match self
                .resolve_via_innertube(video_id, quality, ClientProfile::AndroidMusic, use_auth)
                .await
            {
                Ok(stream) => {
                    if self.verify_stream_accessible(&stream).await {
                        info!(
                            "Resolved verified audio for {video_id} via {} ({} bps, {})",
                            stream.source_client, stream.bitrate, stream.mime_type
                        );
                        self.cache_insert(cache_key, stream.clone());
                        return Ok(stream);
                    }
                    last_err = Some(anyhow::anyhow!(
                        "Innertube stream ({}) blocked past initial chunk (HTTP 403)",
                        stream.source_client
                    ));
                }
                Err(e) => {
                    last_err = Some(e);
                }
            }
        }

        if self.allow_yt_dlp {
            info!("Falling back to yt-dlp for {video_id}");
            let stream = self.resolve_via_yt_dlp(video_id, quality).await?;
            self.cache_insert(cache_key, stream.clone());
            return Ok(stream);
        }

        Err(last_err.unwrap_or_else(|| anyhow::anyhow!("Could not resolve stream for {video_id}")))
    }

    async fn verify_stream_accessible(&self, stream: &ResolvedStream) -> bool {
        let Some(len) = stream.content_length else {
            return true;
        };
        if len <= 256 * 1024 {
            return true;
        }
        let ua = stream
            .user_agent
            .as_deref()
            .unwrap_or("Mozilla/5.0 (Windows NT 10.0; Win64; x64)");

        // Probe right past YouTube's classic 1 MiB (~1:04) cutoff AND the trailing tail in parallel!
        let tail_start = len.saturating_sub(16_384);
        let tail_end = len.saturating_sub(1);
        let mut ranges = vec![(tail_start, tail_end)];
        if len > 1_100_000 {
            // 1,048,576 .. 1,064,959 catches URLs that serve the first 1 MiB and 403 at chunk 2 (1:04).
            ranges.push((1_048_576, 1_064_959));
        }

        let mut probes = JoinSet::new();
        for (start, end) in ranges {
            let http = self.client.http().clone();
            let url = stream.url.clone();
            let ua = ua.to_string();
            probes.spawn(async move {
                match http
                    .get(&url)
                    .header("User-Agent", ua)
                    .header("Range", format!("bytes={start}-{end}"))
                    .timeout(Duration::from_millis(2500))
                    .send()
                    .await
                {
                    Ok(resp) if resp.status().is_success() => true,
                    _ => false,
                }
            });
        }
        while let Some(res) = probes.join_next().await {
            if !matches!(res, Ok(true)) {
                probes.abort_all();
                return false;
            }
        }
        true
    }

    async fn resolve_via_innertube(
        &self,
        video_id: &str,
        quality: AudioQuality,
        profile: ClientProfile,
        use_auth: bool,
    ) -> Result<ResolvedStream> {
        let doc = self
            .client
            .post(
                "player",
                profile,
                json!({
                    "videoId": video_id,
                    "contentCheckOk": true,
                    "racyCheckOk": true
                }),
                use_auth,
            )
            .await?;

        let status = doc
            .pointer("/playabilityStatus/status")
            .and_then(|v| v.as_str())
            .unwrap_or("UNKNOWN");
        if status != "OK" {
            let reason = doc
                .pointer("/playabilityStatus/reason")
                .and_then(|v| v.as_str())
                .unwrap_or("unplayable");
            anyhow::bail!("playabilityStatus={status}: {reason}");
        }

        let loudness_db = doc
            .pointer("/playerConfig/audioConfig/loudnessDb")
            .and_then(|v| v.as_f64())
            .map(|v| v as f32);

        let duration_ms = doc
            .pointer("/videoDetails/lengthSeconds")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<u64>().ok())
            .map(|s| s * 1000)
            .unwrap_or(0);

        let mut candidates = Vec::new();
        for key in ["adaptiveFormats", "formats"] {
            if let Some(arr) = doc
                .pointer(&format!("/streamingData/{key}"))
                .and_then(|v| v.as_array())
            {
                for f in arr {
                    if let Some(s) = parse_format(
                        f,
                        loudness_db,
                        duration_ms,
                        profile.client_name(),
                        Some(profile.user_agent()),
                    ) {
                        candidates.push(s);
                    }
                }
            }
        }

        // Prefer pure-Rust symphonia-decodable audio-only mp4/m4a (AAC) streams first!
        let mut m4a_audio: Vec<ResolvedStream> = candidates
            .iter()
            .filter(|c| c.mime_type.starts_with("audio/mp4"))
            .cloned()
            .collect();

        if m4a_audio.is_empty() {
            // Fallback to progressive mp4 if adaptive audio/mp4 wasn't returned
            m4a_audio = candidates
                .iter()
                .filter(|c| c.mime_type.contains("mp4"))
                .cloned()
                .collect();
        }

        if m4a_audio.is_empty() {
            anyhow::bail!("No direct M4A/MP4 audio stream URL in player response");
        }

        m4a_audio.sort_by_key(|c| c.bitrate);
        let chosen = match quality {
            AudioQuality::Low => m4a_audio.first().cloned(),
            AudioQuality::Medium => {
                // Closest to ~128 kbps (itag 140)
                m4a_audio
                    .iter()
                    .min_by_key(|c| (c.bitrate as i64 - 130_000).abs())
                    .cloned()
            }
            AudioQuality::High => m4a_audio.last().cloned(),
        };

        chosen.context("Empty audio candidate list")
    }

    /// Resolves a direct MP4 video stream URL (<=480p) for displaying the Music Video
    /// inside Now Playing / Zen Theater when switched to `Video` mode.
    pub async fn resolve_video_url(&self, video_id: &str) -> Result<String> {
        // Prefer yt-dlp (most reliable direct MP4 video URL without SABR/PO-token cutoff)
        if self.allow_yt_dlp {
            if let Ok(bin) = self.ensure_yt_dlp().await {
                let page_url = format!("https://music.youtube.com/watch?v={video_id}");
                let output = tokio::time::timeout(
                    Duration::from_secs(30),
                    tokio::process::Command::new(&bin)
                        .args([
                            "-f",
                            "bestvideo[ext=mp4][height<=480]/best[ext=mp4][height<=480]/best[ext=mp4]",
                            "-g",
                            "--no-playlist",
                            "--no-warnings",
                            &page_url,
                        ])
                        .creation_flags(0x0800_0000)
                        .kill_on_drop(true)
                        .output(),
                )
                .await;
                if let Ok(Ok(out)) = output {
                    if out.status.success() {
                        let first_line = String::from_utf8_lossy(&out.stdout)
                            .lines()
                            .map(|l| l.trim())
                            .find(|l| l.starts_with("http"))
                            .map(String::from);
                        if let Some(url) = first_line {
                            info!("Resolved MP4 video URL for {video_id} via yt-dlp");
                            return Ok(url);
                        }
                    }
                } else if output.is_err() {
                    warn!("yt-dlp video URL resolve timed out for {video_id}");
                }
            }
        }

        // Fallback: Innertube progressive/adaptive MP4 video stream
        for profile in [
            ClientProfile::AndroidVr,
            ClientProfile::Ios,
            ClientProfile::TvEmbedded,
        ] {
            if let Ok(doc) = self
                .client
                .post(
                    "player",
                    profile,
                    json!({
                        "videoId": video_id,
                        "contentCheckOk": true,
                        "racyCheckOk": true
                    }),
                    false,
                )
                .await
            {
                let mut best: Option<(u64, String)> = None;
                for key in ["formats", "adaptiveFormats"] {
                    if let Some(arr) = doc
                        .pointer(&format!("/streamingData/{key}"))
                        .and_then(|v| v.as_array())
                    {
                        for f in arr {
                            let mime = f.get("mimeType").and_then(|v| v.as_str()).unwrap_or("");
                            let url = f.get("url").and_then(|v| v.as_str()).unwrap_or("");
                            let h = f.get("height").and_then(|v| v.as_u64()).unwrap_or(0);
                            if mime.starts_with("video/mp4") && !url.is_empty() && h > 0 && h <= 720 {
                                if best.as_ref().map(|(bh, _)| h > *bh).unwrap_or(true) {
                                    best = Some((h, url.to_string()));
                                }
                            }
                        }
                    }
                }
                if let Some((h, url)) = best {
                    info!("Resolved {h}p MP4 video URL for {video_id} via {}", profile.client_name());
                    return Ok(url);
                }
            }
        }

        anyhow::bail!("No playable MP4 video stream found for {video_id}")
    }

    async fn resolve_via_yt_dlp(
        &self,
        video_id: &str,
        quality: AudioQuality,
    ) -> Result<ResolvedStream> {
        let bin = self.ensure_yt_dlp().await?;
        let fmt = match quality {
            AudioQuality::Low => "worstaudio[ext=m4a]/bestaudio[ext=m4a]",
            AudioQuality::Medium => "bestaudio[ext=m4a][abr<=140]/bestaudio[ext=m4a]",
            AudioQuality::High => "bestaudio[ext=m4a]/best[ext=mp4]",
        };
        let url = format!("https://music.youtube.com/watch?v={video_id}");

        let output = tokio::time::timeout(
            Duration::from_secs(30),
            tokio::process::Command::new(&bin)
                .args(["-f", fmt, "-j", "--no-playlist", "--no-warnings", &url])
                .creation_flags(0x0800_0000) // CREATE_NO_WINDOW on Windows
                .kill_on_drop(true)
                .output(),
        )
        .await
        .map_err(|_| anyhow::anyhow!("yt-dlp timed out after 30s"))?
        .context("Failed to spawn yt-dlp")?;

        if !output.status.success() {
            let err = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!("yt-dlp failed: {}", err.trim());
        }

        let json: Value = serde_json::from_slice(&output.stdout).context("Invalid yt-dlp JSON")?;
        let stream_url = json
            .get("url")
            .and_then(|v| v.as_str())
            .context("No url field in yt-dlp output")?
            .to_string();
        let bitrate = json
            .get("abr")
            .and_then(|v| v.as_f64())
            .map(|k| (k * 1000.0) as u64)
            .unwrap_or(128_000);
        let duration_ms = json
            .get("duration")
            .and_then(|v| v.as_f64())
            .map(|s| (s * 1000.0) as u64)
            .unwrap_or(0);
        let content_length = json
            .get("filesize")
            .and_then(|v| v.as_u64())
            .or_else(|| json.get("filesize_approx").and_then(|v| v.as_u64()));

        let user_agent = json
            .pointer("/http_headers/User-Agent")
            .and_then(|v| v.as_str())
            .map(String::from);

        Ok(ResolvedStream {
            url: stream_url,
            mime_type: "audio/mp4".to_string(),
            bitrate,
            content_length,
            duration_ms,
            loudness_db: None,
            source_client: "yt-dlp".to_string(),
            user_agent,
        })
    }

    async fn ensure_yt_dlp(&self) -> Result<PathBuf> {
        let _guard = self.yt_dlp_dl_lock.lock().await;
        if self.yt_dlp_path.exists() {
            return Ok(self.yt_dlp_path.clone());
        }
        // Check PATH first
        if let Ok(Ok(status)) = tokio::time::timeout(
            Duration::from_secs(5),
            tokio::process::Command::new("yt-dlp")
                .arg("--version")
                .creation_flags(0x0800_0000)
                .kill_on_drop(true)
                .status(),
        )
        .await
        {
            if status.success() {
                return Ok(PathBuf::from("yt-dlp"));
            }
        }
        // Auto-download official Windows binary to AppData\RustyYTMusic\bin\yt-dlp.exe
        info!(
            "Downloading yt-dlp fallback binary to {}",
            self.yt_dlp_path.display()
        );
        if let Some(parent) = self.yt_dlp_path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let bytes = self
            .client
            .http()
            .get(YTDLP_WIN_RELEASE_URL)
            .timeout(Duration::from_secs(120))
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        let tmp = self.yt_dlp_path.with_extension("tmp");
        if let Err(e) = tokio::fs::write(&tmp, &bytes).await {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(e.into());
        }
        if let Err(e) = tokio::fs::rename(&tmp, &self.yt_dlp_path).await {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(e.into());
        }
        Ok(self.yt_dlp_path.clone())
    }

    pub fn yt_dlp_installed(&self) -> bool {
        self.yt_dlp_path.exists()
    }

    pub fn yt_dlp_binary_path(&self) -> &Path {
        &self.yt_dlp_path
    }
}

fn parse_format(
    f: &Value,
    loudness_db: Option<f32>,
    fallback_duration_ms: u64,
    client_name: &str,
    user_agent: Option<&str>,
) -> Option<ResolvedStream> {
    let url = f.get("url")?.as_str()?.to_string();
    if url.is_empty() {
        return None;
    }
    let mime_type = f.get("mimeType")?.as_str()?.to_string();
    let bitrate = f.get("bitrate").and_then(|v| v.as_u64()).unwrap_or(0);
    let content_length = f
        .get("contentLength")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<u64>().ok())
        .or_else(|| f.get("contentLength").and_then(|v| v.as_u64()));
    let duration_ms = f
        .get("approxDurationMs")
        .and_then(|v| v.as_str())
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(fallback_duration_ms);
    let fmt_loudness = f
        .get("loudnessDb")
        .and_then(|v| v.as_f64())
        .map(|v| v as f32)
        .or(loudness_db);

    Some(ResolvedStream {
        url,
        mime_type,
        bitrate,
        content_length,
        duration_ms,
        loudness_db: fmt_loudness,
        source_client: client_name.to_string(),
        user_agent: user_agent.map(String::from),
    })
}
