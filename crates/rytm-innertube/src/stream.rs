use crate::client::{ClientProfile, InnertubeClient};
use anyhow::{Context, Result};
use reqwest::StatusCode;
use rytm_core::AudioQuality;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::task::JoinSet;
use tracing::{info, warn};

const YTDLP_WIN_RELEASE_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";

const STREAM_CACHE_TTL: Duration = Duration::from_secs(20 * 60);
const MAX_CACHE_ENTRIES: usize = 256;
const PROBE_TIMEOUT: Duration = Duration::from_secs(4);
const QUALITY_VIDEO_KEY: u8 = 255;

/// Validates a YouTube video ID (`[A-Za-z0-9_-]{6,24}`).
pub fn is_valid_video_id(video_id: &str) -> bool {
    let len = video_id.len();
    (6..=24).contains(&len)
        && video_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Strictly validates a resolved stream URL: must be `https://`, non-empty host,
/// no leading `-`, and no whitespace or control characters.
pub fn is_valid_stream_url(url: &str) -> bool {
    if url.starts_with('-') || !url.starts_with("https://") {
        return false;
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let rest = &url["https://".len()..];
    !rest.is_empty() && !rest.starts_with('/') && !rest.starts_with('?') && !rest.starts_with('#')
}

/// Checks whether a ranged HTTP probe response proves a playable binary stream
/// (requires `206 Partial Content` and rejects `text/html` captive portals).
pub(crate) fn is_acceptable_probe_response(status: StatusCode, content_type: Option<&str>) -> bool {
    if status != StatusCode::PARTIAL_CONTENT {
        return false;
    }
    if let Some(ct) = content_type {
        let ct_lower = ct.trim().to_ascii_lowercase();
        if ct_lower.starts_with("text/html")
            || ct_lower.contains("text/html")
            || ct_lower.starts_with("application/xhtml")
            || ct_lower.starts_with("text/plain")
        {
            return false;
        }
    }
    true
}

/// Selects playable audio candidates from separated adaptive and progressive formats.
/// Primary choice: `audio/mp4` from either list.
/// Fallback ONLY when absent: progressive `formats` with `video/mp4` AND `mp4a` (never adaptive video-only!).
pub(crate) fn select_audio_candidates(
    adaptive: &[ResolvedStream],
    progressive: &[ResolvedStream],
) -> Vec<ResolvedStream> {
    let mut m4a_audio: Vec<ResolvedStream> = adaptive
        .iter()
        .chain(progressive.iter())
        .filter(|c| c.mime_type.to_ascii_lowercase().starts_with("audio/mp4"))
        .cloned()
        .collect();

    if m4a_audio.is_empty() {
        m4a_audio = progressive
            .iter()
            .filter(|c| {
                let mime = c.mime_type.to_ascii_lowercase();
                mime.starts_with("video/mp4") && mime.contains("mp4a")
            })
            .cloned()
            .collect();
    }

    m4a_audio.sort_by_key(|c| c.bitrate);
    m4a_audio
}

fn cache_ttl_for_url(url: &str) -> Duration {
    if let Some(query) = url.split_once('?').map(|(_, q)| q) {
        for pair in query.split('&') {
            if let Some(exp_str) = pair.strip_prefix("expire=") {
                if let Ok(exp_secs) = exp_str.parse::<u64>() {
                    let now_secs = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let remaining = exp_secs.saturating_sub(now_secs).saturating_sub(60);
                    return STREAM_CACHE_TTL.min(Duration::from_secs(remaining));
                }
            }
        }
    }
    STREAM_CACHE_TTL
}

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
    url_cache: Arc<Mutex<HashMap<(String, u8), (ResolvedStream, Instant, Duration)>>>,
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

    /// Evicts a cached audio stream URL (e.g. after a mid-song HTTP drop/403) so the next resolve fetches a fresh URL.
    pub fn invalidate(&self, video_id: &str, quality: AudioQuality) {
        let cache_key = (video_id.to_string(), Self::quality_key(quality));
        if let Ok(mut guard) = self.url_cache.lock() {
            guard.remove(&cache_key);
        }
    }

    /// Evicts a cached video stream URL so the next `resolve_video_stream` fetches a fresh URL.
    pub fn invalidate_video(&self, video_id: &str) {
        let cache_key = (video_id.to_string(), QUALITY_VIDEO_KEY);
        if let Ok(mut guard) = self.url_cache.lock() {
            guard.remove(&cache_key);
        }
    }

    fn cache_get(&self, cache_key: &(String, u8)) -> Option<ResolvedStream> {
        let guard = self.url_cache.lock().ok()?;
        let (cached, ts, ttl) = guard.get(cache_key)?;
        if ts.elapsed() < *ttl {
            Some(cached.clone())
        } else {
            None
        }
    }

    fn cache_insert(&self, cache_key: (String, u8), stream: ResolvedStream) {
        let ttl = cache_ttl_for_url(&stream.url);
        if ttl.is_zero() {
            return;
        }
        if let Ok(mut guard) = self.url_cache.lock() {
            guard.retain(|_, (_, ts, entry_ttl)| ts.elapsed() < *entry_ttl);
            while guard.len() >= MAX_CACHE_ENTRIES {
                let Some(oldest_key) = guard
                    .iter()
                    .min_by_key(|(_, (_, ts, _))| *ts)
                    .map(|(k, _)| k.clone())
                else {
                    break;
                };
                guard.remove(&oldest_key);
            }
            guard.insert(cache_key, (stream, Instant::now(), ttl));
        }
    }

    /// Resolves directly via an *already-installed* `yt-dlp` binary without ever downloading
    /// `yt-dlp.exe` from GitHub. Preferred for mid-song reconnects so a WiFi drop on a clean PC
    /// never stalls for 120s.
    pub async fn resolve_prefer_yt_dlp_existing_only(
        &self,
        video_id: &str,
        quality: AudioQuality,
    ) -> Result<ResolvedStream> {
        if !is_valid_video_id(video_id) {
            anyhow::bail!("Invalid video ID: {video_id:?}");
        }
        self.invalidate(video_id, quality);
        if self.allow_yt_dlp {
            if let Some(bin) = self.find_existing_yt_dlp().await {
                match self.resolve_via_yt_dlp_with_bin(&bin, video_id, quality).await {
                    Ok(stream) => {
                        let cache_key = (video_id.to_string(), Self::quality_key(quality));
                        self.cache_insert(cache_key, stream.clone());
                        info!(
                            "Resolved reconnect stream for {video_id} via existing yt-dlp ({} bps)",
                            stream.bitrate
                        );
                        return Ok(stream);
                    }
                    Err(e) => {
                        warn!("Existing yt-dlp reconnect failed for {video_id}, falling back to Innertube: {e}");
                    }
                }
            }
        }
        self.resolve_internal(video_id, quality, false).await
    }

    /// Resolves directly via `yt-dlp` when available (used on mid-song 403/1MB-cutoff reconnects
    /// so playback resumes cleanly instead of hitting the same Innertube client cutoff twice).
    pub async fn resolve_prefer_yt_dlp(
        &self,
        video_id: &str,
        quality: AudioQuality,
    ) -> Result<ResolvedStream> {
        if !is_valid_video_id(video_id) {
            anyhow::bail!("Invalid video ID: {video_id:?}");
        }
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
        self.resolve_internal(video_id, quality, false).await
    }

    fn quality_key(quality: AudioQuality) -> u8 {
        match quality {
            AudioQuality::Low => 0,
            AudioQuality::Medium => 1,
            AudioQuality::High => 2,
        }
    }

    /// Resolves a directly playable audio stream (preferring M4A/AAC for pure-Rust symphonia decoding).
    /// Checks the TTL/capped in-memory URL cache first, then races direct Innertube clients in parallel
    /// (ANDROID_VR, IOS, TV_EMBEDDED) returning the first verified working stream immediately.
    pub async fn resolve(&self, video_id: &str, quality: AudioQuality) -> Result<ResolvedStream> {
        self.resolve_internal(video_id, quality, self.allow_yt_dlp)
            .await
    }

    async fn resolve_internal(
        &self,
        video_id: &str,
        quality: AudioQuality,
        allow_download_yt_dlp: bool,
    ) -> Result<ResolvedStream> {
        if !is_valid_video_id(video_id) {
            anyhow::bail!("Invalid video ID: {video_id:?}");
        }
        let cache_key = (video_id.to_string(), Self::quality_key(quality));
        if let Some(cached) = self.cache_get(&cache_key) {
            info!(
                "Resolved cached stream URL for {video_id} ({})",
                cached.source_client
            );
            return Ok(cached);
        }

        let mut last_err = None;
        let mut saw_non_network_err = false;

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
                                "Innertube stream ({}) blocked past initial chunk (HTTP 403/invalid)",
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
                    set.abort_all();
                    info!(
                        "Resolved verified audio for {video_id} via {} ({} bps, {}) [parallel race]",
                        stream.source_client, stream.bitrate, stream.mime_type
                    );
                    self.cache_insert(cache_key, stream.clone());
                    return Ok(stream);
                }
                Ok(Err(e)) => {
                    if !is_likely_network_error(&e) {
                        saw_non_network_err = true;
                    }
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
                    saw_non_network_err = true;
                    last_err = Some(anyhow::anyhow!(
                        "Innertube stream ({}) blocked past initial chunk (HTTP 403/invalid)",
                        stream.source_client
                    ));
                }
                Err(e) => {
                    if !is_likely_network_error(&e) {
                        saw_non_network_err = true;
                    }
                    last_err = Some(e);
                }
            }
        }

        // 3. yt-dlp fallback: use existing binary always when allowed; only download if requested AND not purely offline.
        if self.allow_yt_dlp {
            let bin = if allow_download_yt_dlp && saw_non_network_err {
                self.ensure_yt_dlp().await.ok()
            } else {
                self.find_existing_yt_dlp().await
            };
            if let Some(bin) = bin {
                info!("Falling back to yt-dlp for {video_id}");
                let stream = self.resolve_via_yt_dlp_with_bin(&bin, video_id, quality).await?;
                self.cache_insert(cache_key, stream.clone());
                return Ok(stream);
            }
        }

        Err(last_err.unwrap_or_else(|| anyhow::anyhow!("Could not resolve stream for {video_id}")))
    }

    async fn probe_range(&self, url: &str, ua: &str, start: u64, end: u64) -> Option<StatusCode> {
        let resp = self
            .client
            .http()
            .get(url)
            .header("User-Agent", ua)
            .header("Range", format!("bytes={start}-{end}"))
            .timeout(PROBE_TIMEOUT)
            .send()
            .await
            .ok()?;
        let status = resp.status();
        let ct = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok());
        if status == StatusCode::RANGE_NOT_SATISFIABLE {
            return Some(status);
        }
        if is_acceptable_probe_response(status, ct) {
            Some(status)
        } else {
            None
        }
    }

    async fn verify_stream_accessible(&self, stream: &ResolvedStream) -> bool {
        if !is_valid_stream_url(&stream.url) {
            return false;
        }
        let ua = stream
            .user_agent
            .as_deref()
            .unwrap_or("Mozilla/5.0 (Windows NT 10.0; Win64; x64)");

        match stream.content_length {
            Some(0) => false,
            Some(len) if len <= 256 * 1024 => {
                let end = len.saturating_sub(1).min(16_383);
                self.probe_range(&stream.url, ua, 0, end).await == Some(StatusCode::PARTIAL_CONTENT)
            }
            Some(len) => {
                let tail_start = len.saturating_sub(16_384);
                let tail_end = len.saturating_sub(1);
                let mut ranges = vec![(tail_start, tail_end)];
                if len > 1_100_000 {
                    // 1,048,576 .. 1,064,959 catches URLs that serve the first 1 MiB and 403 at chunk 2 (1:04).
                    ranges.push((1_048_576, 1_064_959));
                }
                let mut probes = JoinSet::new();
                for (start, end) in ranges {
                    let this = self.clone();
                    let url = stream.url.clone();
                    let ua = ua.to_string();
                    probes.spawn(async move {
                        this.probe_range(&url, &ua, start, end).await
                            == Some(StatusCode::PARTIAL_CONTENT)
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
            None => {
                // Unknown content length: probe past 1 MiB; if shorter (416), verify head range returns 206 non-HTML.
                match self
                    .probe_range(&stream.url, ua, 1_048_576, 1_064_959)
                    .await
                {
                    Some(StatusCode::PARTIAL_CONTENT) => true,
                    Some(StatusCode::RANGE_NOT_SATISFIABLE) => {
                        self.probe_range(&stream.url, ua, 0, 1_023).await
                            == Some(StatusCode::PARTIAL_CONTENT)
                    }
                    _ => false,
                }
            }
        }
    }

    async fn resolve_via_innertube(
        &self,
        video_id: &str,
        quality: AudioQuality,
        profile: ClientProfile,
        use_auth: bool,
    ) -> Result<ResolvedStream> {
        if !is_valid_video_id(video_id) {
            anyhow::bail!("Invalid video ID: {video_id:?}");
        }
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

        let mut adaptive = Vec::new();
        if let Some(arr) = doc
            .pointer("/streamingData/adaptiveFormats")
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
                    adaptive.push(s);
                }
            }
        }

        let mut progressive = Vec::new();
        if let Some(arr) = doc
            .pointer("/streamingData/formats")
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
                    progressive.push(s);
                }
            }
        }

        let m4a_audio = select_audio_candidates(&adaptive, &progressive);
        if m4a_audio.is_empty() {
            anyhow::bail!("No direct M4A/MP4 audio stream URL in player response");
        }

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

    /// Resolves a direct MP4 video stream (`<=480p`, preferring H.264 `avc1`) with `user_agent`,
    /// `content_length`, strict URL validation, and accessibility verification.
    pub async fn resolve_video_stream(&self, video_id: &str) -> Result<ResolvedStream> {
        if !is_valid_video_id(video_id) {
            anyhow::bail!("Invalid video ID: {video_id:?}");
        }
        let cache_key = (video_id.to_string(), QUALITY_VIDEO_KEY);
        if let Some(cached) = self.cache_get(&cache_key) {
            info!(
                "Resolved cached video stream for {video_id} ({})",
                cached.source_client
            );
            return Ok(cached);
        }

        // 1. Prefer yt-dlp JSON metadata so we retain User-Agent, content_length, and codec info.
        if self.allow_yt_dlp {
            if let Ok(bin) = self.ensure_yt_dlp().await {
                let page_url = format!("https://music.youtube.com/watch?v={video_id}");
                let output = tokio::time::timeout(
                    Duration::from_secs(30),
                    tokio::process::Command::new(&bin)
                        .args([
                            "-f",
                            "bestvideo[vcodec^=avc1][height<=480][ext=mp4]/best[vcodec^=avc1][height<=480][ext=mp4]/bestvideo[height<=480][ext=mp4]/best[height<=480][ext=mp4]",
                            "-j",
                            "--no-playlist",
                            "--no-warnings",
                            "--",
                            &page_url,
                        ])
                        .creation_flags(0x0800_0000)
                        .kill_on_drop(true)
                        .output(),
                )
                .await;
                if let Ok(Ok(out)) = output {
                    if out.status.success() {
                        if let Ok(stream) = parse_yt_dlp_json(&out.stdout, "video/mp4") {
                            if self.verify_stream_accessible(&stream).await {
                                info!("Resolved verified MP4 video stream for {video_id} via yt-dlp");
                                self.cache_insert(cache_key, stream.clone());
                                return Ok(stream);
                            } else {
                                warn!("yt-dlp video stream failed accessibility probe for {video_id}");
                            }
                        }
                    }
                } else if output.is_err() {
                    warn!("yt-dlp video stream resolve timed out for {video_id}");
                }
            }
        }

        // 2. Fallback: Innertube MP4 video stream (prefer H.264 avc1 <=480p, capped at <=480p).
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
                let duration_ms = doc
                    .pointer("/videoDetails/lengthSeconds")
                    .and_then(|v| v.as_str())
                    .and_then(|s| s.parse::<u64>().ok())
                    .map(|s| s * 1000)
                    .unwrap_or(0);
                let mut best: Option<(bool, u64, ResolvedStream)> = None;
                for key in ["formats", "adaptiveFormats"] {
                    if let Some(arr) = doc
                        .pointer(&format!("/streamingData/{key}"))
                        .and_then(|v| v.as_array())
                    {
                        for f in arr {
                            let h = f.get("height").and_then(|v| v.as_u64()).unwrap_or(0);
                            if h == 0 || h > 480 {
                                continue;
                            }
                            let Some(stream) = parse_format(
                                f,
                                None,
                                duration_ms,
                                profile.client_name(),
                                Some(profile.user_agent()),
                            ) else {
                                continue;
                            };
                            let mime_lc = stream.mime_type.to_ascii_lowercase();
                            if !mime_lc.starts_with("video/mp4") {
                                continue;
                            }
                            let is_avc1 = mime_lc.contains("avc1");
                            let better = match &best {
                                None => true,
                                Some((best_avc1, best_h, _)) => {
                                    (is_avc1 && !best_avc1) || (is_avc1 == *best_avc1 && h > *best_h)
                                }
                            };
                            if better {
                                best = Some((is_avc1, h, stream));
                            }
                        }
                    }
                }
                if let Some((_is_avc1, h, stream)) = best {
                    if self.verify_stream_accessible(&stream).await {
                        info!(
                            "Resolved verified {h}p MP4 video stream for {video_id} via {}",
                            profile.client_name()
                        );
                        self.cache_insert(cache_key, stream.clone());
                        return Ok(stream);
                    }
                }
            }
        }

        anyhow::bail!("No playable <=480p MP4 video stream found for {video_id}")
    }

    /// Resolves a direct MP4 video stream URL (<=480p) for displaying the Music Video
    /// inside Now Playing / Zen Theater when switched to `Video` mode.
    pub async fn resolve_video_url(&self, video_id: &str) -> Result<String> {
        self.resolve_video_stream(video_id).await.map(|s| s.url)
    }

    async fn resolve_via_yt_dlp(
        &self,
        video_id: &str,
        quality: AudioQuality,
    ) -> Result<ResolvedStream> {
        let bin = self.ensure_yt_dlp().await?;
        self.resolve_via_yt_dlp_with_bin(&bin, video_id, quality)
            .await
    }

    async fn resolve_via_yt_dlp_with_bin(
        &self,
        bin: &Path,
        video_id: &str,
        quality: AudioQuality,
    ) -> Result<ResolvedStream> {
        if !is_valid_video_id(video_id) {
            anyhow::bail!("Invalid video ID: {video_id:?}");
        }
        let fmt = match quality {
            AudioQuality::Low => "worstaudio[ext=m4a]/bestaudio[ext=m4a]",
            AudioQuality::Medium => "bestaudio[ext=m4a][abr<=140]/bestaudio[ext=m4a]",
            AudioQuality::High => "bestaudio[ext=m4a]/best[ext=mp4]",
        };
        let url = format!("https://music.youtube.com/watch?v={video_id}");

        let output = tokio::time::timeout(
            Duration::from_secs(30),
            tokio::process::Command::new(bin)
                .args(["-f", fmt, "-j", "--no-playlist", "--no-warnings", "--", &url])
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

        let stream = parse_yt_dlp_json(&output.stdout, "audio/mp4")?;
        if !self.verify_stream_accessible(&stream).await {
            anyhow::bail!("yt-dlp stream failed accessibility probe (non-206 or HTML response)");
        }
        Ok(stream)
    }

    async fn find_existing_yt_dlp(&self) -> Option<PathBuf> {
        if self.yt_dlp_path.exists() {
            return Some(self.yt_dlp_path.clone());
        }
        if let Ok(Ok(status)) = tokio::time::timeout(
            Duration::from_secs(3),
            tokio::process::Command::new("yt-dlp")
                .arg("--version")
                .creation_flags(0x0800_0000)
                .kill_on_drop(true)
                .status(),
        )
        .await
        {
            if status.success() {
                return Some(PathBuf::from("yt-dlp"));
            }
        }
        None
    }

    async fn ensure_yt_dlp(&self) -> Result<PathBuf> {
        let _guard = self.yt_dlp_dl_lock.lock().await;
        if let Some(existing) = self.find_existing_yt_dlp().await {
            return Ok(existing);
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
        if bytes.len() < 1_000_000 || !bytes.starts_with(b"MZ") {
            anyhow::bail!("Downloaded yt-dlp binary failed basic PE/size sanity check");
        }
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

fn is_likely_network_error(err: &anyhow::Error) -> bool {
    if let Some(req_err) = err.downcast_ref::<reqwest::Error>() {
        return req_err.is_connect() || req_err.is_timeout();
    }
    let msg = err.to_string().to_ascii_lowercase();
    msg.contains("dns")
        || msg.contains("failed to connect")
        || msg.contains("timed out")
        || msg.contains("network unreachable")
        || msg.contains("connection refused")
        || msg.contains("error sending request")
}

fn parse_yt_dlp_json(stdout: &[u8], default_mime: &str) -> Result<ResolvedStream> {
    let json: Value = serde_json::from_slice(stdout).context("Invalid yt-dlp JSON")?;
    let stream_url = json
        .get("url")
        .and_then(|v| v.as_str())
        .context("No url field in yt-dlp output")?
        .to_string();
    if !is_valid_stream_url(&stream_url) {
        anyhow::bail!("Rejected invalid stream URL from yt-dlp");
    }

    let vcodec = json.get("vcodec").and_then(|v| v.as_str()).unwrap_or("none");
    let acodec = json.get("acodec").and_then(|v| v.as_str()).unwrap_or("none");
    let ext = json.get("ext").and_then(|v| v.as_str()).unwrap_or("");
    let mime_type = if vcodec != "none" && !vcodec.is_empty() {
        let container = if ext.is_empty() { "mp4" } else { ext };
        if acodec != "none" && !acodec.is_empty() {
            format!("video/{container}; codecs=\"{vcodec}, {acodec}\"")
        } else {
            format!("video/{container}; codecs=\"{vcodec}\"")
        }
    } else if acodec != "none" && !acodec.is_empty() {
        let container = match ext {
            "m4a" | "mp4" | "" => "mp4",
            other => other,
        };
        format!("audio/{container}; codecs=\"{acodec}\"")
    } else {
        default_mime.to_string()
    };

    let bitrate = json
        .get("tbr")
        .or_else(|| json.get("abr"))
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
        mime_type,
        bitrate,
        content_length,
        duration_ms,
        loudness_db: None,
        source_client: "yt-dlp".to_string(),
        user_agent,
    })
}

fn parse_format(
    f: &Value,
    loudness_db: Option<f32>,
    fallback_duration_ms: u64,
    client_name: &str,
    user_agent: Option<&str>,
) -> Option<ResolvedStream> {
    let url = f.get("url")?.as_str()?;
    if !is_valid_stream_url(url) {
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
        url: url.to_string(),
        mime_type,
        bitrate,
        content_length,
        duration_ms,
        loudness_db: fmt_loudness,
        source_client: client_name.to_string(),
        user_agent: user_agent.map(String::from),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(mime: &str, bitrate: u64) -> ResolvedStream {
        ResolvedStream {
            url: "https://example.googlevideo.com/videoplayback?id=1".into(),
            mime_type: mime.into(),
            bitrate,
            content_length: Some(2_000_000),
            duration_ms: 180_000,
            loudness_db: None,
            source_client: "TEST".into(),
            user_agent: None,
        }
    }

    #[test]
    fn rejects_adaptive_video_only_mp4_fallback() {
        let adaptive = vec![
            stream("video/mp4; codecs=\"avc1.640028\"", 4_000_000),
            stream("audio/webm; codecs=\"opus\"", 160_000),
        ];
        let progressive_silent = vec![stream("video/mp4; codecs=\"avc1.42001E\"", 500_000)];
        assert!(select_audio_candidates(&adaptive, &progressive_silent).is_empty());

        let progressive_muxed = vec![stream("video/mp4; codecs=\"avc1.42001E, mp4a.40.2\"", 600_000)];
        let picked = select_audio_candidates(&adaptive, &progressive_muxed);
        assert_eq!(picked.len(), 1);
        assert_eq!(picked[0].bitrate, 600_000);
    }

    #[test]
    fn prefers_audio_mp4_over_progressive_mp4() {
        let adaptive = vec![
            stream("audio/mp4; codecs=\"mp4a.40.2\"", 128_000),
            stream("video/mp4; codecs=\"avc1.640028\"", 5_000_000),
        ];
        let progressive = vec![stream("video/mp4; codecs=\"avc1.42001E, mp4a.40.2\"", 800_000)];
        let picked = select_audio_candidates(&adaptive, &progressive);
        assert_eq!(picked.len(), 1);
        assert!(picked[0].mime_type.starts_with("audio/mp4"));
    }

    #[test]
    fn validates_stream_urls_strictly() {
        assert!(is_valid_stream_url("https://rr1---sn.googlevideo.com/videoplayback?a=1"));
        assert!(!is_valid_stream_url("http://example.com/video.mp4"));
        assert!(!is_valid_stream_url("-https://example.com/video.mp4"));
        assert!(!is_valid_stream_url("--exec=calc"));
        assert!(!is_valid_stream_url("https://example.com/a b"));
        assert!(!is_valid_stream_url("https://example.com/a\nb"));
        assert!(!is_valid_stream_url("https://example.com/a\x00b"));
        assert!(!is_valid_stream_url("https:///nohost"));
        assert!(!is_valid_stream_url("https://"));
    }

    #[test]
    fn validates_video_ids() {
        assert!(is_valid_video_id("dQw4w9WgXcQ"));
        assert!(is_valid_video_id("abc_12-XYZ"));
        assert!(!is_valid_video_id("short"));
        assert!(!is_valid_video_id("this_video_id_is_far_too_long_12345"));
        assert!(!is_valid_video_id("abc&list=PL123"));
        assert!(!is_valid_video_id("abc def123"));
        assert!(!is_valid_video_id("../etc/passwd"));
    }

    #[test]
    fn probe_requires_206_and_rejects_captive_portal_html() {
        assert!(is_acceptable_probe_response(
            StatusCode::PARTIAL_CONTENT,
            Some("audio/mp4")
        ));
        assert!(is_acceptable_probe_response(
            StatusCode::PARTIAL_CONTENT,
            Some("application/octet-stream")
        ));
        assert!(is_acceptable_probe_response(StatusCode::PARTIAL_CONTENT, None));
        assert!(!is_acceptable_probe_response(
            StatusCode::OK,
            Some("audio/mp4")
        ));
        assert!(!is_acceptable_probe_response(
            StatusCode::PARTIAL_CONTENT,
            Some("text/html; charset=utf-8")
        ));
        assert!(!is_acceptable_probe_response(
            StatusCode::OK,
            Some("text/html")
        ));
        assert!(!is_acceptable_probe_response(
            StatusCode::FORBIDDEN,
            Some("audio/mp4")
        ));
    }

    #[test]
    fn cache_evicts_oldest_when_capped() {
        let client = InnertubeClient::new(None).unwrap();
        let resolver = StreamResolver::new(client, PathBuf::from("nonexistent.exe"), false);
        for i in 0..(MAX_CACHE_ENTRIES + 20) {
            resolver.cache_insert(
                (format!("vid_{i:04}"), 2),
                stream("audio/mp4", 128_000),
            );
        }
        let guard = resolver.url_cache.lock().unwrap();
        assert_eq!(guard.len(), MAX_CACHE_ENTRIES);
    }
}
