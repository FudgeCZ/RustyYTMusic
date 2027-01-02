use crate::dsp::{DspProcessor, equal_power_crossfade};
use crate::source::{SkipTrailingProbeSource, StreamingHttpSource};
use crate::spectrum::{SPECTRUM_BANDS, SharedSpectrum, SpectrumAnalyzer};
use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rytm_core::EqSettings;
use std::collections::VecDeque;
use std::fs::File;
use std::path::PathBuf;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
};
use std::thread;
use std::time::{Duration, Instant};
use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase};
use tokio::sync::mpsc;
use tracing::{error, info, warn};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    Stopped,
    Loading,
    Playing,
    Paused,
}

#[derive(Debug, Clone)]
pub enum AudioSourceSpec {
    LocalFile {
        video_id: String,
        path: PathBuf,
        loudness_db: Option<f32>,
        duration_hint_ms: u64,
    },
    HttpStream {
        video_id: String,
        url: String,
        content_length: Option<u64>,
        user_agent: Option<String>,
        temp_path: PathBuf,
        final_cache_path: Option<PathBuf>,
        loudness_db: Option<f32>,
        duration_hint_ms: u64,
    },
}

impl AudioSourceSpec {
    pub fn video_id(&self) -> &str {
        match self {
            Self::LocalFile { video_id, .. } | Self::HttpStream { video_id, .. } => video_id,
        }
    }

    pub fn loudness_db(&self) -> Option<f32> {
        match self {
            Self::LocalFile { loudness_db, .. } | Self::HttpStream { loudness_db, .. } => {
                *loudness_db
            }
        }
    }

    pub fn duration_hint_ms(&self) -> u64 {
        match self {
            Self::LocalFile {
                duration_hint_ms, ..
            }
            | Self::HttpStream {
                duration_hint_ms, ..
            } => *duration_hint_ms,
        }
    }
}

#[derive(Debug, Clone)]
pub enum AudioCommand {
    Play {
        spec: AudioSourceSpec,
        start_ms: u64,
        play_seq: u64,
    },
    PreloadNext {
        spec: AudioSourceSpec,
    },
    ClearPreload,
    Pause,
    Resume,
    Seek(u64),
    SetVolume(f32),
    SetMuted(bool),
    SetMonoAudio(bool),
    SetOutputDevice(Option<String>),
    SetEq(EqSettings),
    SetSpeed(f32),
    SetCrossfade(u8),
    SetNormalize(bool),
    SetTargetLufs(f32),
    SetFadeOnPause(bool),
    Stop,
}

#[derive(Debug, Clone)]
pub enum AudioEvent {
    StateChanged {
        state: PlaybackState,
        play_seq: u64,
    },
    Position {
        video_id: String,
        position_ms: u64,
        duration_ms: u64,
        buffer_ratio: f32,
        play_seq: u64,
    },
    /// Fired when active track smoothly transitioned into the preloaded next deck
    TransitionedToPreloaded {
        video_id: String,
    },
    /// Fired when active track finished with no preloaded deck ready
    TrackEnded {
        video_id: String,
        play_seq: u64,
    },
    /// Fired when the active stream dropped or failed mid-track (so the app can reconnect & resume at `position_ms` instead of skipping)
    StreamFailed {
        video_id: String,
        position_ms: u64,
        error: String,
        play_seq: u64,
    },
    /// Fired when an HTTP stream finished writing through to disk cache
    StreamCached {
        video_id: String,
        path: PathBuf,
        size_bytes: u64,
    },
    Error(String),
}

/// Lists available audio output device names on the current host (deduplicated in host order).
pub fn list_output_devices() -> Vec<String> {
    let host = cpal::default_host();
    let Ok(devices) = host.output_devices() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for dev in devices {
        if let Ok(desc) = dev.description() {
            let name = desc.name().trim().to_string();
            if !name.is_empty() && !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

/// Wait-free, lock-free single-producer single-consumer stereo ring buffer (`f32` bits).
struct SpscRing {
    buf: Box<[AtomicU32]>,
    mask: usize,
    head: AtomicUsize,
    tail: AtomicUsize,
    clear_gen: AtomicUsize,
    clear_target: AtomicUsize,
}

impl SpscRing {
    fn new(min_capacity: usize) -> Self {
        let cap = min_capacity.max(1024).next_power_of_two();
        let buf = (0..cap)
            .map(|_| AtomicU32::new(0.0f32.to_bits()))
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Self {
            buf,
            mask: cap - 1,
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
            clear_gen: AtomicUsize::new(0),
            clear_target: AtomicUsize::new(0),
        }
    }

    #[inline]
    fn capacity(&self) -> usize {
        self.buf.len()
    }

    #[inline]
    fn len_producer(&self) -> usize {
        self.head
            .load(Ordering::Relaxed)
            .wrapping_sub(self.tail.load(Ordering::Acquire))
    }

    /// Requests that the consumer discard all samples written so far without blocking.
    fn clear(&self) {
        let h = self.head.load(Ordering::Relaxed);
        self.clear_target.store(h, Ordering::Release);
        self.clear_gen.fetch_add(1, Ordering::Release);
    }

    fn push_slice(&self, samples: &[f32]) -> usize {
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        let free = self.capacity().saturating_sub(head.wrapping_sub(tail));
        let count = samples.len().min(free);
        for (i, &s) in samples[..count].iter().enumerate() {
            let clean = if s.is_finite() { s } else { 0.0 };
            self.buf[(head.wrapping_add(i)) & self.mask].store(clean.to_bits(), Ordering::Relaxed);
        }
        self.head.store(head.wrapping_add(count), Ordering::Release);
        count
    }

    #[inline]
    fn sync_clear_consumer(&self, seen_clear_gen: &mut usize) {
        let clear_gen = self.clear_gen.load(Ordering::Acquire);
        if clear_gen != *seen_clear_gen {
            *seen_clear_gen = clear_gen;
            let target = self.clear_target.load(Ordering::Acquire);
            let head = self.head.load(Ordering::Acquire);
            let tail = self.tail.load(Ordering::Relaxed);
            if target.wrapping_sub(tail) <= head.wrapping_sub(tail) {
                self.tail.store(target, Ordering::Release);
            }
        }
    }

    #[inline]
    fn pop_stereo_consumer(&self) -> Option<(f32, f32)> {
        let tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);
        if head.wrapping_sub(tail) < 2 {
            return None;
        }
        let l = f32::from_bits(self.buf[tail & self.mask].load(Ordering::Relaxed));
        let r = f32::from_bits(self.buf[tail.wrapping_add(1) & self.mask].load(Ordering::Relaxed));
        self.tail.store(tail.wrapping_add(2), Ordering::Release);
        Some((l, r))
    }
}

struct Deck {
    video_id: String,
    is_local: bool,
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    sample_rate: u32,
    duration_ms: u64,
    loudness_db: Option<f32>,
    pcm_queue: VecDeque<f32>, // interleaved stereo f32 at deck.sample_rate
    interleaved_scratch: Vec<f32>,
    eof: bool,
    stream_error: Option<String>,
    buffer_ratio: Arc<AtomicU32>,
    decoded_frames: u64,
    /// Fractional sample phase for resampling + playback speed
    resample_phase: f64,
    last_l: f32,
    last_r: f32,
}

fn hint_ext_from_path_or_url(s: &str) -> &'static str {
    let clean = s.split('?').next().unwrap_or(s).to_lowercase();
    if clean.ends_with(".mp3") {
        "mp3"
    } else if clean.ends_with(".flac") {
        "flac"
    } else if clean.ends_with(".ogg") || clean.ends_with(".opus") {
        "ogg"
    } else if clean.ends_with(".wav") {
        "wav"
    } else if clean.ends_with(".webm") || clean.ends_with(".mkv") {
        "webm"
    } else {
        "m4a"
    }
}

impl Deck {
    fn open(
        spec: AudioSourceSpec,
        event_tx: mpsc::UnboundedSender<AudioEvent>,
        cancel_flag: Option<Arc<AtomicBool>>,
    ) -> Result<Self> {
        let video_id = spec.video_id().to_string();
        let loudness_db = spec.loudness_db().filter(|v| v.is_finite());
        let duration_hint_ms = spec.duration_hint_ms();
        let is_local = matches!(spec, AudioSourceSpec::LocalFile { .. });

        let buffer_ratio = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
        let (media_source, ext_hint, probing_flag): (
            Box<dyn MediaSource>,
            &'static str,
            Option<Arc<AtomicBool>>,
        ) = match spec {
            AudioSourceSpec::LocalFile { path, .. } => {
                buffer_ratio.store(1.0_f32.to_bits(), Ordering::Relaxed);
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| hint_ext_from_path_or_url(&format!("x.{e}")))
                    .unwrap_or("m4a");
                (
                    Box::new(File::open(&path).context("Cannot open local audio file")?),
                    ext,
                    None,
                )
            }
            AudioSourceSpec::HttpStream {
                video_id: vid,
                url,
                content_length,
                user_agent,
                temp_path,
                final_cache_path,
                ..
            } => {
                buffer_ratio.store(0.0_f32.to_bits(), Ordering::Relaxed);
                let ext = hint_ext_from_path_or_url(&url);
                let tx_clone = event_tx.clone();
                let src = StreamingHttpSource::open(
                    url,
                    content_length,
                    user_agent,
                    temp_path,
                    final_cache_path,
                    buffer_ratio.clone(),
                    cancel_flag,
                    Some(Box::new(move |path, size_bytes| {
                        let _ = tx_clone.send(AudioEvent::StreamCached {
                            video_id: vid,
                            path,
                            size_bytes,
                        });
                    })),
                )?;
                let (wrapped, flag) = SkipTrailingProbeSource::new(src);
                (Box::new(wrapped), ext, Some(flag))
            }
        };

        let mss = MediaSourceStream::new(media_source, Default::default());
        let mut hint = Hint::new();
        hint.with_extension(ext_hint);

        let format = symphonia::default::get_probe()
            .probe(
                &hint,
                mss,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|e| anyhow::anyhow!("Symphonia failed to probe audio stream: {e}"))?;

        if let Some(flag) = probing_flag {
            flag.store(false, Ordering::Relaxed);
        }

        let (track_id, time_base, audio_params, track_frames) = format
            .tracks()
            .iter()
            .find_map(|t| match &t.codec_params {
                Some(CodecParameters::Audio(ap)) => {
                    Some((t.id, t.time_base, ap.clone(), t.num_frames))
                }
                _ => None,
            })
            .context("No playable audio track in container")?;

        let sample_rate = audio_params.sample_rate.unwrap_or(44_100);
        let duration_ms = track_frames
            .map(|n| (n * 1000) / sample_rate.max(1) as u64)
            .filter(|&d| d > 0)
            .unwrap_or(duration_hint_ms);

        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(&audio_params, &AudioDecoderOptions::default())
            .context("Symphonia could not initialize audio decoder")?;

        Ok(Self {
            video_id,
            is_local,
            format,
            decoder,
            track_id,
            time_base,
            sample_rate,
            duration_ms,
            loudness_db,
            pcm_queue: VecDeque::with_capacity(16384),
            interleaved_scratch: Vec::with_capacity(8192),
            eof: false,
            stream_error: None,
            buffer_ratio,
            decoded_frames: 0,
            resample_phase: 0.0,
            last_l: 0.0,
            last_r: 0.0,
        })
    }

    fn seek(&mut self, target_ms: u64) -> bool {
        let clamped_ms = if self.duration_ms > 0 {
            target_ms.min(self.duration_ms)
        } else {
            target_ms
        };
        let secs = (clamped_ms / 1000) as i64;
        let nanos = ((clamped_ms % 1000) * 1_000_000) as u32;
        let Some(time) = Time::try_new(secs, nanos) else {
            return false;
        };
        let res = self.format.seek(
            SeekMode::Coarse,
            SeekTo::Time {
                time,
                track_id: Some(self.track_id),
            },
        );
        match res {
            Ok(seeked) => {
                self.decoder.reset();
                self.pcm_queue.clear();
                self.eof = false;
                self.stream_error = None;
                self.resample_phase = 0.0;
                self.last_l = 0.0;
                self.last_r = 0.0;
                self.decoded_frames = self
                    .time_base
                    .and_then(|tb| tb.calc_time(seeked.actual_ts))
                    .map(|actual_time| {
                        let actual_secs = actual_time.as_secs_f64().max(0.0);
                        (actual_secs * self.sample_rate as f64).round() as u64
                    })
                    .unwrap_or_else(|| (clamped_ms * self.sample_rate as u64) / 1000);
                true
            }
            Err(e) => {
                warn!("Seek failed for {} to {clamped_ms}ms: {e:?}", self.video_id);
                false
            }
        }
    }

    fn position_ms_f64(&self) -> f64 {
        let queued_frames = (self.pcm_queue.len() / 2) as u64;
        let played = self.decoded_frames.saturating_sub(queued_frames);
        (played as f64 * 1000.0) / self.sample_rate.max(1) as f64
    }

    fn position_ms(&self) -> u64 {
        self.position_ms_f64().max(0.0) as u64
    }

    fn buffer_ratio(&self) -> f32 {
        let r = f32::from_bits(self.buffer_ratio.load(Ordering::Relaxed));
        if r.is_finite() { r.clamp(0.0, 1.0) } else { 0.0 }
    }

    fn remaining_ms_f64(&self) -> f64 {
        (self.duration_ms as f64 - self.position_ms_f64()).max(0.0)
    }

    fn fill_until(&mut self, min_stereo_samples: usize) {
        while self.pcm_queue.len() < min_stereo_samples * 2 && !self.eof {
            match self.format.next_packet() {
                Ok(Some(packet)) => {
                    if packet.track_id != self.track_id {
                        continue;
                    }
                    match self.decoder.decode(&packet) {
                        Ok(decoded) => {
                            let decoded_sr = decoded.spec().rate();
                            if decoded_sr >= 8000 && decoded_sr != self.sample_rate {
                                let old_sr = self.sample_rate.max(1) as u128;
                                self.decoded_frames = (self.decoded_frames as u128
                                    * decoded_sr as u128
                                    / old_sr)
                                    as u64;
                                self.sample_rate = decoded_sr;
                            }
                            let ch = decoded.spec().channels().count().max(1);
                            self.interleaved_scratch.clear();
                            decoded.copy_to_vec_interleaved::<f32>(&mut self.interleaved_scratch);
                            let frames = self.interleaved_scratch.len() / ch;
                            match ch {
                                1 => {
                                    for &s in &self.interleaved_scratch {
                                        let v = if s.is_finite() { s } else { 0.0 };
                                        self.pcm_queue.push_back(v);
                                        self.pcm_queue.push_back(v);
                                    }
                                }
                                2 => {
                                    for f in 0..frames {
                                        let l = self.interleaved_scratch[f * 2];
                                        let r = self.interleaved_scratch[f * 2 + 1];
                                        self.pcm_queue.push_back(if l.is_finite() { l } else { 0.0 });
                                        self.pcm_queue.push_back(if r.is_finite() { r } else { 0.0 });
                                    }
                                }
                                3 => {
                                    // FL, FR, FC
                                    for f in 0..frames {
                                        let base = f * ch;
                                        let fl = self.interleaved_scratch[base];
                                        let fr = self.interleaved_scratch[base + 1];
                                        let fc = self.interleaved_scratch[base + 2];
                                        let l = (fl + 0.7071 * fc) * 0.65;
                                        let r = (fr + 0.7071 * fc) * 0.65;
                                        self.pcm_queue.push_back(if l.is_finite() { l } else { 0.0 });
                                        self.pcm_queue.push_back(if r.is_finite() { r } else { 0.0 });
                                    }
                                }
                                _ => {
                                    // Simple ITU surround downmix (FL, FR, FC, [LFE], [BL, BR])
                                    for f in 0..frames {
                                        let base = f * ch;
                                        let fl = self.interleaved_scratch[base];
                                        let fr = self.interleaved_scratch[base + 1];
                                        let fc = self.interleaved_scratch[base + 2];
                                        let (bl, br) = if ch >= 6 {
                                            (
                                                self.interleaved_scratch[base + 4],
                                                self.interleaved_scratch[base + 5],
                                            )
                                        } else {
                                            (0.0, 0.0)
                                        };
                                        let l = (fl + 0.7071 * fc + 0.7071 * bl) * 0.55;
                                        let r = (fr + 0.7071 * fc + 0.7071 * br) * 0.55;
                                        self.pcm_queue.push_back(if l.is_finite() { l } else { 0.0 });
                                        self.pcm_queue.push_back(if r.is_finite() { r } else { 0.0 });
                                    }
                                }
                            }
                            self.decoded_frames += frames as u64;
                        }
                        Err(SymphoniaError::DecodeError(_)) => continue,
                        Err(e) => {
                            let pos = self.position_ms();
                            warn!(
                                "Audio decode error for {} at {pos}ms/{}ms: {e}",
                                self.video_id, self.duration_ms
                            );
                            self.stream_error = Some(format!("Decode error: {e}"));
                            self.eof = true;
                            break;
                        }
                    }
                }
                Ok(None) => {
                    if !self.is_local {
                        let pos = self.position_ms();
                        let rem = self.duration_ms.saturating_sub(pos);
                        if self.duration_ms > 15_000 && rem > 10_000 {
                            warn!(
                                "Premature EOF for HTTP stream {} at {pos}ms/{}ms (rem {rem}ms)",
                                self.video_id, self.duration_ms
                            );
                            self.stream_error =
                                Some("Stream ended unexpectedly before track finished".into());
                        }
                    }
                    self.eof = true;
                    break;
                }
                Err(SymphoniaError::IoError(ref e))
                    if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    if !self.is_local {
                        let pos = self.position_ms();
                        let rem = self.duration_ms.saturating_sub(pos);
                        if self.duration_ms > 15_000 && rem > 2_000 {
                            warn!(
                                "Premature UnexpectedEof for HTTP stream {} at {pos}ms/{}ms (rem {rem}ms)",
                                self.video_id, self.duration_ms
                            );
                            self.stream_error =
                                Some("Audio connection closed unexpectedly".into());
                        }
                    }
                    self.eof = true;
                    break;
                }
                Err(e) => {
                    let pos = self.position_ms();
                    warn!(
                        "Audio stream I/O error for {} at {pos}ms/{}ms: {e}",
                        self.video_id, self.duration_ms
                    );
                    self.stream_error = Some(format!("Stream read failed: {e}"));
                    self.eof = true;
                    break;
                }
            }
        }
    }

    /// Pulls a single stereo frame resampled to `out_sr` at `speed`.
    fn next_resampled_frame(&mut self, out_sr: u32, speed: f32) -> Option<(f32, f32)> {
        self.fill_until(64);
        if self.pcm_queue.len() < 2 {
            return None;
        }
        let safe_speed = sanitize_speed(speed);
        if !self.resample_phase.is_finite() || self.resample_phase < 0.0 {
            self.resample_phase = 0.0;
        }
        let step = (self.sample_rate as f64 / out_sr.max(1) as f64) * (safe_speed as f64);
        while self.resample_phase >= 1.0 {
            if self.pcm_queue.len() < 2 {
                return None;
            }
            self.last_l = self.pcm_queue.pop_front().unwrap_or(0.0);
            self.last_r = self.pcm_queue.pop_front().unwrap_or(0.0);
            self.resample_phase -= 1.0;
        }
        let next_l = *self.pcm_queue.front().unwrap_or(&self.last_l);
        let next_r = *self.pcm_queue.get(1).unwrap_or(&self.last_r);
        let t = self.resample_phase as f32;
        let out_l = self.last_l + (next_l - self.last_l) * t;
        let out_r = self.last_r + (next_r - self.last_r) * t;
        self.resample_phase += step;
        Some((out_l, out_r))
    }

    fn is_finished(&self) -> bool {
        self.eof && self.pcm_queue.len() < 2
    }
}

struct SharedCancels {
    play: Arc<AtomicBool>,
    preload: Arc<AtomicBool>,
}

pub struct AudioEngine {
    cmd_tx: std::sync::mpsc::Sender<AudioCommand>,
    shutdown: Arc<AtomicBool>,
    cancels: Arc<Mutex<SharedCancels>>,
    spectrum: Arc<SharedSpectrum>,
}

impl AudioEngine {
    pub fn spawn() -> (Self, mpsc::UnboundedReceiver<AudioEvent>) {
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<AudioCommand>();
        let (event_tx, event_rx) = mpsc::unbounded_channel::<AudioEvent>();
        let shutdown = Arc::new(AtomicBool::new(false));
        let shutdown_bg = shutdown.clone();
        let cancels = Arc::new(Mutex::new(SharedCancels {
            play: Arc::new(AtomicBool::new(false)),
            preload: Arc::new(AtomicBool::new(false)),
        }));
        let cancels_bg = cancels.clone();
        let spectrum = Arc::new(SharedSpectrum::new());
        let spectrum_bg = spectrum.clone();

        thread::Builder::new()
            .name("rytm-audio-engine".into())
            .spawn(move || run_audio_thread(cmd_rx, event_tx, shutdown_bg, cancels_bg, spectrum_bg))
            .expect("Failed to spawn audio thread");

        (
            Self {
                cmd_tx,
                shutdown,
                cancels,
                spectrum,
            },
            event_rx,
        )
    }

    pub fn send(&self, cmd: AudioCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn spectrum_snapshot(&self) -> [f32; SPECTRUM_BANDS] {
        self.spectrum.snapshot()
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Ok(c) = self.cancels.lock() {
            c.play.store(true, Ordering::Relaxed);
            c.preload.store(true, Ordering::Relaxed);
        }
        let _ = self.cmd_tx.send(AudioCommand::Stop);
    }
}

#[derive(Clone)]
struct OutputCallbackState {
    ring: Arc<SpscRing>,
    playing_flag: Arc<AtomicBool>,
    fade_env_bits: Arc<AtomicU32>,
    fade_target_bits: Arc<AtomicU32>,
    fade_step_bits: Arc<AtomicU32>,
    seen_clear_gen: usize,
    last_l: f32,
    last_r: f32,
}

struct OutputStreamHandle {
    _stream: cpal::Stream,
    sample_rate: u32,
    ring: Arc<SpscRing>,
    error_flag: Arc<AtomicBool>,
    device_name: String,
    fade_env_bits: Arc<AtomicU32>,
    fade_target_bits: Arc<AtomicU32>,
}

fn select_output_device(host: &cpal::Host, preferred: Option<&str>) -> Option<(cpal::Device, String)> {
    if let Some(target_name) = preferred.filter(|s| !s.trim().is_empty()) {
        if let Ok(devices) = host.output_devices() {
            for dev in devices {
                if let Ok(desc) = dev.description() {
                    if desc.name() == target_name {
                        return Some((dev, desc.name().to_string()));
                    }
                }
            }
        }
        warn!("Requested output device '{target_name}' not found; falling back to default");
    }
    let dev = host.default_output_device()?;
    let name = dev
        .description()
        .map(|d| d.name().to_string())
        .unwrap_or_else(|_| "Default".to_string());
    Some((dev, name))
}

#[inline]
fn sanitize_sample(s: f32) -> f32 {
    if s.is_finite() {
        s.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

#[inline]
fn sanitize_speed(s: f32) -> f32 {
    if s.is_finite() { s.clamp(0.5, 2.0) } else { 1.0 }
}

#[inline]
fn sanitize_volume(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.5)
    } else {
        0.85
    }
}

#[inline]
fn f32_to_i16(s: f32) -> i16 {
    (sanitize_sample(s) * i16::MAX as f32).round() as i16
}

#[inline]
fn f32_to_u16(s: f32) -> u16 {
    // CPAL U16 zero midpoint is 32768 (1 << 15).
    (32_768.0 + sanitize_sample(s) * 32_767.0)
        .round()
        .clamp(0.0, u16::MAX as f32) as u16
}

#[inline]
fn f32_to_i24(s: f32) -> cpal::I24 {
    let v = (sanitize_sample(s) * 8_388_607.0).round() as i32;
    cpal::I24::new(v.clamp(-8_388_608, 8_388_607)).unwrap_or(cpal::Sample::EQUILIBRIUM)
}

#[inline]
fn f32_to_i32(s: f32) -> i32 {
    (sanitize_sample(s) as f64 * i32::MAX as f64).round() as i32
}

fn open_output_stream(
    preferred_device: Option<&str>,
    playing_flag: Arc<AtomicBool>,
) -> Result<OutputStreamHandle> {
    let host = cpal::default_host();
    let (device, device_name) = select_output_device(&host, preferred_device)
        .context("No audio output device found")?;
    let default_cfg = device
        .default_output_config()
        .context("Audio config error")?;

    let out_sr = default_cfg.sample_rate().max(8000);
    let out_channels = default_cfg.channels() as usize;
    let sample_format = default_cfg.sample_format();
    let stream_cfg: cpal::StreamConfig = default_cfg.into();

    // ~1s power-of-two capacity so non-blocking clear/seek never collides with producer writes.
    let ring = Arc::new(SpscRing::new((out_sr as usize) * 2));
    let error_flag = Arc::new(AtomicBool::new(false));
    let err_flag_cb = error_flag.clone();

    let fade_frames = ((out_sr as usize) * 40 / 1000).max(1);
    let fade_env_bits = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
    let fade_target_bits = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
    let fade_step_bits = Arc::new(AtomicU32::new((1.0_f32 / fade_frames as f32).to_bits()));

    let err_fn = move |err| {
        warn!("CPAL audio output error (scheduling device recovery): {err}");
        err_flag_cb.store(true, Ordering::Release);
    };

    let mut cb_state = OutputCallbackState {
        ring: ring.clone(),
        playing_flag,
        fade_env_bits: fade_env_bits.clone(),
        fade_target_bits: fade_target_bits.clone(),
        fade_step_bits: fade_step_bits.clone(),
        seen_clear_gen: 0,
        last_l: 0.0,
        last_r: 0.0,
    };

    let build_res = match sample_format {
        cpal::SampleFormat::F32 => device.build_output_stream(
            stream_cfg,
            move |data: &mut [f32], _| {
                write_output_samples(data, out_channels, &mut cb_state, sanitize_sample);
            },
            err_fn,
            None,
        ),
        cpal::SampleFormat::F64 => device.build_output_stream(
            stream_cfg,
            move |data: &mut [f64], _| {
                write_output_samples(data, out_channels, &mut cb_state, |s| {
                    sanitize_sample(s) as f64
                });
            },
            err_fn,
            None,
        ),
        cpal::SampleFormat::I16 => device.build_output_stream(
            stream_cfg,
            move |data: &mut [i16], _| {
                write_output_samples(data, out_channels, &mut cb_state, f32_to_i16);
            },
            err_fn,
            None,
        ),
        cpal::SampleFormat::U16 => device.build_output_stream(
            stream_cfg,
            move |data: &mut [u16], _| {
                write_output_samples(data, out_channels, &mut cb_state, f32_to_u16);
            },
            err_fn,
            None,
        ),
        cpal::SampleFormat::I24 => device.build_output_stream(
            stream_cfg,
            move |data: &mut [cpal::I24], _| {
                write_output_samples(data, out_channels, &mut cb_state, f32_to_i24);
            },
            err_fn,
            None,
        ),
        cpal::SampleFormat::I32 => device.build_output_stream(
            stream_cfg,
            move |data: &mut [i32], _| {
                write_output_samples(data, out_channels, &mut cb_state, f32_to_i32);
            },
            err_fn,
            None,
        ),
        other => {
            anyhow::bail!("Unsupported audio sample format: {other:?}");
        }
    };

    let stream = build_res.context("Failed to open audio output")?;
    stream.play().context("Failed to start audio output stream")?;
    info!(
        "CPAL output initialized on '{device_name}' at {out_sr} Hz ({out_channels} ch, {sample_format:?})"
    );

    Ok(OutputStreamHandle {
        _stream: stream,
        sample_rate: out_sr,
        ring,
        error_flag,
        device_name,
        fade_env_bits,
        fade_target_bits,
    })
}

fn run_audio_thread(
    cmd_rx: std::sync::mpsc::Receiver<AudioCommand>,
    event_tx: mpsc::UnboundedSender<AudioEvent>,
    shutdown: Arc<AtomicBool>,
    cancels: Arc<Mutex<SharedCancels>>,
    spectrum: Arc<SharedSpectrum>,
) {
    let playing_flag = Arc::new(AtomicBool::new(false));
    let mut selected_device: Option<String> = None;
    let mut output_handle: Option<OutputStreamHandle> =
        match open_output_stream(selected_device.as_deref(), playing_flag.clone()) {
            Ok(h) => Some(h),
            Err(e) => {
                warn!("Initial audio output open failed (will retry): {e}");
                let _ = event_tx.send(AudioEvent::Error(format!("{e}")));
                None
            }
        };

    let mut out_sr = output_handle.as_ref().map(|h| h.sample_rate).unwrap_or(48_000);
    let mut dsp = DspProcessor::new(out_sr);
    let mut analyzer = SpectrumAnalyzer::new(out_sr);
    let mut active_deck: Option<Deck> = None;
    let mut next_deck: Option<Deck> = None;
    let mut state = PlaybackState::Stopped;
    let mut active_play_seq: u64 = 0;
    let mut open_gen: u64 = 0;
    let mut preload_gen: u64 = 0;
    let mut in_flight_preload_vid: Option<String> = None;
    let mut pause_while_loading = false;
    let mut play_cancel = Arc::new(AtomicBool::new(false));
    let mut preload_cancel = Arc::new(AtomicBool::new(false));
    let mut speed: f32 = 1.0;
    let mut crossfade_secs: u8 = 0;
    let mut fade_on_pause = false;
    let mut last_tick = Instant::now();
    let mut last_device_retry = Instant::now();

    let mut max_ring_samples = (out_sr as usize) / 4 * 2; // ~250ms low-latency buffer
    let mut produced: Vec<f32> = Vec::new();
    let (preloaded_tx, preloaded_rx) = std::sync::mpsc::sync_channel::<(u64, Deck)>(2);
    let (play_opened_tx, play_opened_rx) =
        std::sync::mpsc::sync_channel::<(u64, u64, Result<Deck>)>(2);

    let set_output_fade = |handle: &Option<OutputStreamHandle>, env: Option<f32>, target: f32| {
        if let Some(h) = handle {
            if let Some(e) = env {
                h.fade_env_bits.store(e.clamp(0.0, 1.0).to_bits(), Ordering::Release);
            }
            h.fade_target_bits
                .store(target.clamp(0.0, 1.0).to_bits(), Ordering::Release);
        }
    };

    let rebuild_output = |handle: &mut Option<OutputStreamHandle>,
                          preferred: Option<&str>,
                          out_sr: &mut u32,
                          max_ring_samples: &mut usize,
                          dsp: &mut DspProcessor,
                          analyzer: &mut SpectrumAnalyzer,
                          playing_flag: &Arc<AtomicBool>,
                          state: PlaybackState,
                          emit_err: bool| {
        // Drop old stream before opening replacement so WASAPI exclusive/shared devices release cleanly.
        *handle = None;
        match open_output_stream(preferred, playing_flag.clone()) {
            Ok(new_h) => {
                if new_h.sample_rate != *out_sr {
                    *out_sr = new_h.sample_rate;
                    *max_ring_samples = (*out_sr as usize) / 4 * 2;
                    dsp.set_sample_rate(*out_sr);
                    *analyzer = SpectrumAnalyzer::new(*out_sr);
                }
                let is_playing = state == PlaybackState::Playing;
                new_h
                    .fade_env_bits
                    .store((if is_playing { 1.0_f32 } else { 0.0_f32 }).to_bits(), Ordering::Release);
                new_h
                    .fade_target_bits
                    .store((if is_playing { 1.0_f32 } else { 0.0_f32 }).to_bits(), Ordering::Release);
                playing_flag.store(is_playing, Ordering::Release);
                info!("Output stream active on '{}'", new_h.device_name);
                *handle = Some(new_h);
            }
            Err(e) => {
                warn!("Audio output reopen failed: {e}");
                if emit_err {
                    let _ = event_tx.send(AudioEvent::Error(format!("Audio device error: {e}")));
                }
            }
        }
    };

    while !shutdown.load(Ordering::Relaxed) {
        // 1. Drain pending commands FIRST so stale opened/preloaded decks are immediately rejected.
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                AudioCommand::Play {
                    spec,
                    start_ms,
                    play_seq,
                } => {
                    play_cancel.store(true, Ordering::Relaxed);
                    preload_cancel.store(true, Ordering::Relaxed);
                    active_play_seq = play_seq;
                    open_gen = open_gen.wrapping_add(1);
                    preload_gen = preload_gen.wrapping_add(1);
                    in_flight_preload_vid = None;
                    pause_while_loading = false;
                    active_deck = None;
                    next_deck = None;
                    dsp.reset();
                    state = PlaybackState::Loading;
                    playing_flag.store(false, Ordering::Release);
                    set_output_fade(&output_handle, Some(1.0), 1.0);
                    if let Some(h) = &output_handle {
                        h.ring.clear();
                    }
                    let _ = event_tx.send(AudioEvent::StateChanged {
                        state,
                        play_seq: active_play_seq,
                    });

                    let cancel = Arc::new(AtomicBool::new(false));
                    play_cancel = cancel.clone();
                    if let Ok(mut c) = cancels.lock() {
                        c.play = cancel.clone();
                    }
                    let req_gen = open_gen;
                    let ev_tx = event_tx.clone();
                    let out_tx = play_opened_tx.clone();
                    let _ = thread::Builder::new()
                        .name("rytm-audio-open".into())
                        .spawn(move || {
                            let res = Deck::open(spec, ev_tx, Some(cancel.clone())).map(|mut deck| {
                                if start_ms > 0 && !cancel.load(Ordering::Relaxed) {
                                    let _ = deck.seek(start_ms);
                                }
                                deck
                            });
                            if !cancel.load(Ordering::Relaxed) {
                                let _ = out_tx.send((req_gen, play_seq, res));
                            }
                        });
                }
                AudioCommand::PreloadNext { spec } => {
                    let vid = spec.video_id();
                    let already_loaded = next_deck.as_ref().map(|d| d.video_id.as_str()) == Some(vid);
                    let already_loading = in_flight_preload_vid.as_deref() == Some(vid);
                    if !already_loaded && !already_loading {
                        preload_cancel.store(true, Ordering::Relaxed);
                        let cancel = Arc::new(AtomicBool::new(false));
                        preload_cancel = cancel.clone();
                        if let Ok(mut c) = cancels.lock() {
                            c.preload = cancel.clone();
                        }
                        preload_gen = preload_gen.wrapping_add(1);
                        let req_gen = preload_gen;
                        in_flight_preload_vid = Some(vid.to_string());
                        let ev_tx = event_tx.clone();
                        let out_tx = preloaded_tx.clone();
                        thread::Builder::new()
                            .name("rytm-audio-preload".into())
                            .spawn(move || match Deck::open(spec, ev_tx, Some(cancel.clone())) {
                                Ok(mut d) => {
                                    if !cancel.load(Ordering::Relaxed) {
                                        d.fill_until(4096);
                                        if !cancel.load(Ordering::Relaxed) {
                                            let _ = out_tx.send((req_gen, d));
                                        }
                                    }
                                }
                                Err(e) => {
                                    if !cancel.load(Ordering::Relaxed) {
                                        warn!("Preload next deck failed: {e}");
                                    }
                                }
                            })
                            .ok();
                    }
                }
                AudioCommand::ClearPreload => {
                    preload_cancel.store(true, Ordering::Relaxed);
                    preload_gen = preload_gen.wrapping_add(1);
                    in_flight_preload_vid = None;
                    next_deck = None;
                }
                AudioCommand::Pause => {
                    if state == PlaybackState::Loading {
                        pause_while_loading = true;
                    } else if state == PlaybackState::Playing {
                        state = PlaybackState::Paused;
                        if fade_on_pause && output_handle.is_some() {
                            // Non-destructive fade: callback ramps fade_env to 0.0 without discarding buffered audio,
                            // then clears playing_flag once silent.
                            set_output_fade(&output_handle, None, 0.0);
                        } else {
                            set_output_fade(&output_handle, Some(0.0), 0.0);
                            playing_flag.store(false, Ordering::Release);
                        }
                        let _ = event_tx.send(AudioEvent::StateChanged {
                            state,
                            play_seq: active_play_seq,
                        });
                    }
                }
                AudioCommand::Resume => {
                    if state == PlaybackState::Loading {
                        pause_while_loading = false;
                    } else if state == PlaybackState::Paused && active_deck.is_some() {
                        state = PlaybackState::Playing;
                        if fade_on_pause {
                            // Ramp smoothly up from current fade_env (click-free even on rapid Pause->Resume).
                            set_output_fade(&output_handle, None, 1.0);
                        } else {
                            set_output_fade(&output_handle, Some(1.0), 1.0);
                        }
                        playing_flag.store(true, Ordering::Release);
                        let _ = event_tx.send(AudioEvent::StateChanged {
                            state,
                            play_seq: active_play_seq,
                        });
                    }
                }
                AudioCommand::Seek(ms) => {
                    if let Some(deck) = active_deck.as_mut() {
                        if deck.seek(ms) {
                            dsp.reset();
                            if let Some(h) = &output_handle {
                                h.ring.clear();
                            }
                            // If seeking back out of crossfade, rewind any partially consumed next_deck.
                            if let Some(nd) = next_deck.as_mut() {
                                if nd.position_ms() > 0 {
                                    let _ = nd.seek(0);
                                }
                            }
                            let _ = event_tx.send(AudioEvent::Position {
                                video_id: deck.video_id.clone(),
                                position_ms: deck.position_ms(),
                                duration_ms: deck.duration_ms,
                                buffer_ratio: deck.buffer_ratio(),
                                play_seq: active_play_seq,
                            });
                        }
                    }
                }
                AudioCommand::SetVolume(v) => dsp.set_volume(sanitize_volume(v)),
                AudioCommand::SetMuted(m) => dsp.set_muted(m),
                AudioCommand::SetMonoAudio(m) => dsp.set_mono_audio(m),
                AudioCommand::SetOutputDevice(name) => {
                    let normalized = name
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());
                    if normalized != selected_device || output_handle.is_none() {
                        selected_device = normalized;
                        last_device_retry = Instant::now();
                        rebuild_output(
                            &mut output_handle,
                            selected_device.as_deref(),
                            &mut out_sr,
                            &mut max_ring_samples,
                            &mut dsp,
                            &mut analyzer,
                            &playing_flag,
                            state,
                            true,
                        );
                    }
                }
                AudioCommand::SetEq(eq) => dsp.set_eq(eq),
                AudioCommand::SetSpeed(s) => speed = sanitize_speed(s),
                AudioCommand::SetCrossfade(secs) => crossfade_secs = secs.min(12),
                AudioCommand::SetNormalize(n) => dsp.set_normalize_enabled(n),
                AudioCommand::SetTargetLufs(lufs) => dsp.set_target_lufs(lufs),
                AudioCommand::SetFadeOnPause(enabled) => fade_on_pause = enabled,
                AudioCommand::Stop => {
                    play_cancel.store(true, Ordering::Relaxed);
                    preload_cancel.store(true, Ordering::Relaxed);
                    open_gen = open_gen.wrapping_add(1);
                    preload_gen = preload_gen.wrapping_add(1);
                    in_flight_preload_vid = None;
                    pause_while_loading = false;
                    active_deck = None;
                    next_deck = None;
                    dsp.reset();
                    state = PlaybackState::Stopped;
                    playing_flag.store(false, Ordering::Release);
                    set_output_fade(&output_handle, Some(0.0), 0.0);
                    if let Some(h) = &output_handle {
                        h.ring.clear();
                    }
                    let _ = event_tx.send(AudioEvent::StateChanged {
                        state,
                        play_seq: active_play_seq,
                    });
                }
            }
        }

        // 2. Drain preloaded & newly opened decks (discarding stale generations).
        while let Ok((req_gen, d)) = preloaded_rx.try_recv() {
            if req_gen == preload_gen {
                in_flight_preload_vid = None;
                next_deck = Some(d);
            }
        }
        while let Ok((req_gen, seq, res)) = play_opened_rx.try_recv() {
            if req_gen != open_gen {
                continue;
            }
            match res {
                Ok(deck) => {
                    dsp.reset();
                    dsp.set_track_loudness(deck.loudness_db);
                    let vid = deck.video_id.clone();
                    let dur = deck.duration_ms;
                    let pos = deck.position_ms();
                    let buf = deck.buffer_ratio();
                    active_deck = Some(deck);
                    if pause_while_loading {
                        pause_while_loading = false;
                        state = PlaybackState::Paused;
                        set_output_fade(&output_handle, Some(0.0), 0.0);
                        playing_flag.store(false, Ordering::Release);
                    } else {
                        state = PlaybackState::Playing;
                        set_output_fade(&output_handle, Some(1.0), 1.0);
                        playing_flag.store(true, Ordering::Release);
                    }
                    let _ = event_tx.send(AudioEvent::StateChanged {
                        state,
                        play_seq: seq,
                    });
                    let _ = event_tx.send(AudioEvent::Position {
                        video_id: vid,
                        position_ms: pos,
                        duration_ms: dur,
                        buffer_ratio: buf,
                        play_seq: seq,
                    });
                }
                Err(e) => {
                    if !play_cancel.load(Ordering::Relaxed) {
                        error!("Audio open failed: {e}");
                        active_deck = None;
                        state = PlaybackState::Stopped;
                        pause_while_loading = false;
                        playing_flag.store(false, Ordering::Release);
                        let _ = event_tx.send(AudioEvent::StateChanged {
                            state,
                            play_seq: seq,
                        });
                        let _ = event_tx.send(AudioEvent::Error(format!("Playback failed: {e}")));
                    }
                }
            }
        }

        // 3. Automatic device-disconnect recovery.
        let needs_reopen = output_handle
            .as_ref()
            .map(|h| h.error_flag.load(Ordering::Acquire))
            .unwrap_or(true);
        if needs_reopen && last_device_retry.elapsed() >= Duration::from_millis(750) {
            last_device_retry = Instant::now();
            rebuild_output(
                &mut output_handle,
                selected_device.as_deref(),
                &mut out_sr,
                &mut max_ring_samples,
                &mut dsp,
                &mut analyzer,
                &playing_flag,
                state,
                false,
            );
        }

        // 4. Decode, per-deck normalize, crossfade, DSP, and push to lock-free ring buffer.
        if state == PlaybackState::Playing {
            let need_frames = output_handle
                .as_ref()
                .map(|h| max_ring_samples.saturating_sub(h.ring.len_producer()) / 2)
                .unwrap_or(0);

            if need_frames > 0 {
                produced.clear();
                produced.reserve(need_frames * 2);
                let mut transitioned_vid: Option<String> = None;
                let mut ended_vid: Option<String> = None;
                let mut failed_info: Option<(String, u64, String)> = None;

                if let Some(deck) = active_deck.as_mut() {
                    let cf_ms = (crossfade_secs as u64) * 1000;
                    for _ in 0..need_frames {
                        let rem_ms = deck.remaining_ms_f64();
                        let next_ok = next_deck
                            .as_ref()
                            .map(|nd| nd.stream_error.is_none())
                            .unwrap_or(false);
                        let in_crossfade = cf_ms > 0
                            && deck.duration_ms > cf_ms
                            && next_ok
                            && rem_ms <= cf_ms as f64;

                        match deck.next_resampled_frame(out_sr, speed) {
                            Some((l1, r1)) => {
                                let g1 = dsp.norm_gain_for(deck.loudness_db);
                                let (ml, mr) = if in_crossfade {
                                    let progress = (1.0 - (rem_ms / cf_ms as f64)) as f32;
                                    let (w_out, w_in) = equal_power_crossfade(progress);
                                    if let Some(nd) = next_deck.as_mut() {
                                        if nd.stream_error.is_none() {
                                            if let Some((l2, r2)) =
                                                nd.next_resampled_frame(out_sr, speed)
                                            {
                                                let g2 = dsp.norm_gain_for(nd.loudness_db);
                                                (
                                                    l1 * g1 * w_out + l2 * g2 * w_in,
                                                    r1 * g1 * w_out + r2 * g2 * w_in,
                                                )
                                            } else {
                                                (l1 * g1 * w_out, r1 * g1 * w_out)
                                            }
                                        } else {
                                            (l1 * g1, r1 * g1)
                                        }
                                    } else {
                                        (l1 * g1, r1 * g1)
                                    }
                                } else {
                                    (l1 * g1, r1 * g1)
                                };
                                let (pl, pr) = dsp.process_stereo_normalized(ml, mr);
                                produced.push(pl);
                                produced.push(pr);
                            }
                            None => {
                                if let Some(err) = deck.stream_error.take() {
                                    failed_info =
                                        Some((deck.video_id.clone(), deck.position_ms(), err));
                                    break;
                                } else if deck.is_finished() {
                                    if let Some(nd) = next_deck.take() {
                                        if nd.stream_error.is_none() {
                                            transitioned_vid = Some(nd.video_id.clone());
                                            dsp.set_track_loudness(nd.loudness_db);
                                            *deck = nd;
                                            let g_new = dsp.norm_gain_for(deck.loudness_db);
                                            if let Some((l, r)) =
                                                deck.next_resampled_frame(out_sr, speed)
                                            {
                                                let (pl, pr) = dsp
                                                    .process_stereo_normalized(l * g_new, r * g_new);
                                                produced.push(pl);
                                                produced.push(pr);
                                            }
                                            break;
                                        } else {
                                            warn!(
                                                "Dropping failed preloaded deck {}: {:?}",
                                                nd.video_id, nd.stream_error
                                            );
                                            ended_vid = Some(deck.video_id.clone());
                                            break;
                                        }
                                    } else {
                                        ended_vid = Some(deck.video_id.clone());
                                        break;
                                    }
                                } else {
                                    break;
                                }
                            }
                        }
                    }
                }

                if !produced.is_empty() {
                    if let Some(levels) = analyzer.push_stereo(&produced) {
                        spectrum.store(&levels);
                    }
                    if let Some(h) = &output_handle {
                        h.ring.push_slice(&produced);
                    }
                }

                if let Some((vid, pos_ms, error)) = failed_info {
                    active_deck = None;
                    state = PlaybackState::Loading;
                    playing_flag.store(false, Ordering::Release);
                    let _ = event_tx.send(AudioEvent::StateChanged {
                        state,
                        play_seq: active_play_seq,
                    });
                    let _ = event_tx.send(AudioEvent::StreamFailed {
                        video_id: vid,
                        position_ms: pos_ms,
                        error,
                        play_seq: active_play_seq,
                    });
                } else if let Some(vid) = transitioned_vid {
                    let _ = event_tx.send(AudioEvent::TransitionedToPreloaded { video_id: vid });
                } else if let Some(vid) = ended_vid {
                    active_deck = None;
                    state = PlaybackState::Stopped;
                    playing_flag.store(false, Ordering::Release);
                    let _ = event_tx.send(AudioEvent::StateChanged {
                        state,
                        play_seq: active_play_seq,
                    });
                    let _ = event_tx.send(AudioEvent::TrackEnded {
                        video_id: vid,
                        play_seq: active_play_seq,
                    });
                }
            }

            if last_tick.elapsed() >= Duration::from_millis(100) {
                last_tick = Instant::now();
                if let Some(deck) = &active_deck {
                    let _ = event_tx.send(AudioEvent::Position {
                        video_id: deck.video_id.clone(),
                        position_ms: deck.position_ms(),
                        duration_ms: deck.duration_ms,
                        buffer_ratio: deck.buffer_ratio(),
                        play_seq: active_play_seq,
                    });
                }
            }

            thread::sleep(Duration::from_millis(8));
        } else {
            analyzer.reset();
            spectrum.decay_toward_zero(0.75);
            thread::sleep(Duration::from_millis(25));
        }
    }
}

fn write_output_samples<T: Copy + Default>(
    data: &mut [T],
    out_channels: usize,
    cb: &mut OutputCallbackState,
    convert: impl Fn(f32) -> T,
) {
    let zero = convert(0.0);
    if out_channels == 0 || data.is_empty() {
        data.fill(zero);
        return;
    }

    cb.ring.sync_clear_consumer(&mut cb.seen_clear_gen);

    if !cb.playing_flag.load(Ordering::Acquire) {
        cb.last_l = 0.0;
        cb.last_r = 0.0;
        data.fill(zero);
        return;
    }

    let mut env = f32::from_bits(cb.fade_env_bits.load(Ordering::Relaxed));
    if !env.is_finite() {
        env = 0.0;
    }
    let target = f32::from_bits(cb.fade_target_bits.load(Ordering::Relaxed));
    let target = if target.is_finite() {
        target.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let step = f32::from_bits(cb.fade_step_bits.load(Ordering::Relaxed));
    let step = if step.is_finite() && step > 0.0 {
        step
    } else {
        1.0
    };

    // Once fade-out hits silence, hold position without popping buffered frames or racing playing_flag.
    if env == 0.0 && target == 0.0 {
        cb.last_l = 0.0;
        cb.last_r = 0.0;
        data.fill(zero);
        return;
    }

    let frames = data.len() / out_channels;
    for f in 0..frames {
        let (l, r) = match cb.ring.pop_stereo_consumer() {
            Some((sl, sr)) => {
                cb.last_l = sl;
                cb.last_r = sr;
                (sl, sr)
            }
            None => {
                // Smooth underrun ramp-to-zero avoids harsh clicks on brief stalls.
                cb.last_l *= 0.85;
                cb.last_r *= 0.85;
                if cb.last_l.abs() < 1e-5 {
                    cb.last_l = 0.0;
                }
                if cb.last_r.abs() < 1e-5 {
                    cb.last_r = 0.0;
                }
                (cb.last_l, cb.last_r)
            }
        };

        if env < target {
            env = (env + step).min(target);
        } else if env > target {
            env = (env - step).max(target);
        }

        let sl = l * env;
        let sr = r * env;
        if out_channels == 1 {
            data[f] = convert((sl + sr) * 0.5);
        } else {
            let base = f * out_channels;
            data[base] = convert(sl);
            data[base + 1] = convert(sr);
            for extra in 2..out_channels {
                data[base + extra] = zero;
            }
        }
    }

    cb.fade_env_bits.store(env.to_bits(), Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_conversions_handle_midpoints_rounding_and_nan() {
        assert_eq!(f32_to_u16(0.0), 32_768);
        assert_eq!(f32_to_u16(f32::NAN), 32_768);
        assert_eq!(f32_to_u16(2.0), 65_535);
        assert_eq!(f32_to_u16(-2.0), 1);

        assert_eq!(f32_to_i16(0.0), 0);
        assert_eq!(f32_to_i16(f32::NAN), 0);
        assert_eq!(f32_to_i16(2.0), i16::MAX);
        assert_eq!(f32_to_i16(-2.0), -i16::MAX);

        assert_eq!(f32_to_i32(f32::NAN), 0);
        assert_eq!(f32_to_i32(2.0), i32::MAX);
        assert_eq!(f32_to_i32(-2.0), -i32::MAX);

        assert_eq!(f32_to_i24(0.0), cpal::Sample::EQUILIBRIUM);
        assert_eq!(f32_to_i24(f32::NAN), cpal::Sample::EQUILIBRIUM);
    }

    #[test]
    fn spsc_ring_roundtrip_and_nonblocking_clear() {
        let ring = SpscRing::new(16);
        assert_eq!(ring.push_slice(&[0.1, -0.1, 0.2, -0.2, f32::NAN, 0.3]), 6);
        let mut seen_clear = 0;
        ring.sync_clear_consumer(&mut seen_clear);
        let (l, r) = ring.pop_stereo_consumer().unwrap();
        assert!((l - 0.1).abs() < 1e-6 && (r + 0.1).abs() < 1e-6);

        ring.clear();
        assert_eq!(ring.push_slice(&[0.9, -0.9]), 2);
        ring.sync_clear_consumer(&mut seen_clear);
        let (l2, r2) = ring.pop_stereo_consumer().unwrap();
        assert!((l2 - 0.9).abs() < 1e-6 && (r2 + 0.9).abs() < 1e-6);
        assert!(ring.pop_stereo_consumer().is_none());
    }

    #[test]
    fn write_output_handles_zero_channels_and_mono_downmix() {
        let ring = Arc::new(SpscRing::new(64));
        ring.push_slice(&[0.5, -0.1]);
        let mut cb = OutputCallbackState {
            ring,
            playing_flag: Arc::new(AtomicBool::new(true)),
            fade_env_bits: Arc::new(AtomicU32::new(1.0_f32.to_bits())),
            fade_target_bits: Arc::new(AtomicU32::new(1.0_f32.to_bits())),
            fade_step_bits: Arc::new(AtomicU32::new(1.0_f32.to_bits())),
            seen_clear_gen: 0,
            last_l: 0.0,
            last_r: 0.0,
        };
        let mut empty = [1.0_f32; 4];
        write_output_samples(&mut empty, 0, &mut cb, sanitize_sample);
        assert_eq!(empty, [0.0; 4]);

        let mut mono = [0.0_f32; 1];
        write_output_samples(&mut mono, 1, &mut cb, sanitize_sample);
        assert!((mono[0] - 0.2).abs() < 1e-5);
    }

    #[test]
    fn list_output_devices_returns_non_empty_unique_names() {
        let devs = list_output_devices();
        let mut uniq = devs.clone();
        uniq.sort();
        uniq.dedup();
        assert_eq!(devs.len(), uniq.len());
    }

    #[test]
    fn speed_and_volume_sanitizers_reject_nan_and_inf() {
        assert_eq!(sanitize_speed(f32::NAN), 1.0);
        assert_eq!(sanitize_speed(f32::INFINITY), 1.0);
        assert_eq!(sanitize_speed(0.1), 0.5);
        assert_eq!(sanitize_speed(4.0), 2.0);
        assert_eq!(sanitize_volume(f32::NAN), 0.85);
        assert_eq!(sanitize_volume(f32::NEG_INFINITY), 0.85);
        assert_eq!(sanitize_volume(-1.0), 0.0);
        assert_eq!(sanitize_volume(3.0), 1.5);
    }
}
