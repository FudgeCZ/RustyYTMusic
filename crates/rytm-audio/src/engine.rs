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
    atomic::{AtomicBool, AtomicU32, Ordering},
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
use symphonia::core::units::Time;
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

struct Deck {
    video_id: String,
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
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

impl Deck {
    fn open(
        spec: AudioSourceSpec,
        event_tx: mpsc::UnboundedSender<AudioEvent>,
        cancel_flag: Option<Arc<AtomicBool>>,
    ) -> Result<Self> {
        let video_id = spec.video_id().to_string();
        let loudness_db = spec.loudness_db();
        let duration_hint_ms = spec.duration_hint_ms();

        let buffer_ratio = Arc::new(AtomicU32::new(1.0_f32.to_bits()));
        let (media_source, ext_hint, probing_flag): (
            Box<dyn MediaSource>,
            &'static str,
            Option<Arc<AtomicBool>>,
        ) = match spec {
            AudioSourceSpec::LocalFile { path, .. } => {
                buffer_ratio.store(1.0_f32.to_bits(), Ordering::Relaxed);
                let ext = match path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_lowercase())
                    .as_deref()
                {
                    Some("mp3") => "mp3",
                    Some("flac") => "flac",
                    Some("ogg") => "ogg",
                    Some("wav") => "wav",
                    Some("webm") | Some("mkv") => "webm",
                    _ => "m4a",
                };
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
                (Box::new(wrapped), "m4a", Some(flag))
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

        let (track_id, audio_params, track_frames) = format
            .tracks()
            .iter()
            .find_map(|t| match &t.codec_params {
                Some(CodecParameters::Audio(ap)) => Some((t.id, ap.clone(), t.num_frames)),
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
            format,
            decoder,
            track_id,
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
        let secs = (target_ms / 1000) as i64;
        let nanos = ((target_ms % 1000) * 1_000_000) as u32;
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
        if res.is_ok() {
            self.decoder.reset();
            self.pcm_queue.clear();
            self.eof = false;
            self.stream_error = None;
            self.decoded_frames = (target_ms * self.sample_rate as u64) / 1000;
            self.resample_phase = 0.0;
            true
        } else {
            warn!("Seek failed for {} to {target_ms}ms: {:?}", self.video_id, res.err());
            false
        }
    }

    fn position_ms(&self) -> u64 {
        let queued_frames = (self.pcm_queue.len() / 2) as u64;
        let played = self.decoded_frames.saturating_sub(queued_frames);
        (played * 1000) / self.sample_rate.max(1) as u64
    }

    fn buffer_ratio(&self) -> f32 {
        f32::from_bits(self.buffer_ratio.load(Ordering::Relaxed)).clamp(0.0, 1.0)
    }

    fn remaining_ms(&self) -> u64 {
        self.duration_ms.saturating_sub(self.position_ms())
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
                            let ch = decoded.spec().channels().count().max(1);
                            self.interleaved_scratch.clear();
                            decoded.copy_to_vec_interleaved::<f32>(&mut self.interleaved_scratch);
                            let frames = self.interleaved_scratch.len() / ch;
                            if ch == 1 {
                                for &s in &self.interleaved_scratch {
                                    self.pcm_queue.push_back(s);
                                    self.pcm_queue.push_back(s);
                                }
                            } else {
                                for f in 0..frames {
                                    self.pcm_queue.push_back(self.interleaved_scratch[f * ch]);
                                    self.pcm_queue.push_back(self.interleaved_scratch[f * ch + 1]);
                                }
                            }
                            self.decoded_frames += frames as u64;
                        }
                        Err(SymphoniaError::DecodeError(_)) => continue,
                        Err(e) => {
                            let pos = self.position_ms();
                            warn!("Audio decode error for {} at {pos}ms/{}ms: {e}", self.video_id, self.duration_ms);
                            self.stream_error = Some(format!("Decode error: {e}"));
                            self.eof = true;
                            break;
                        }
                    }
                }
                Ok(None) => {
                    let pos = self.position_ms();
                    let rem = self.duration_ms.saturating_sub(pos);
                    if self.duration_ms > 15_000 && rem > 10_000 {
                        warn!("Premature EOF for {} at {pos}ms/{}ms (rem {rem}ms)", self.video_id, self.duration_ms);
                        self.stream_error = Some("Stream ended unexpectedly before track finished".into());
                    }
                    self.eof = true;
                    break;
                }
                Err(SymphoniaError::IoError(ref e))
                    if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    let pos = self.position_ms();
                    let rem = self.duration_ms.saturating_sub(pos);
                    if self.duration_ms > 15_000 && rem > 10_000 {
                        warn!("Premature UnexpectedEof for {} at {pos}ms/{}ms (rem {rem}ms)", self.video_id, self.duration_ms);
                        self.stream_error = Some("Audio connection closed unexpectedly".into());
                    }
                    self.eof = true;
                    break;
                }
                Err(e) => {
                    let pos = self.position_ms();
                    warn!("Audio stream I/O error for {} at {pos}ms/{}ms: {e}", self.video_id, self.duration_ms);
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
        let step = (self.sample_rate as f64 / out_sr.max(1) as f64) * (speed.clamp(0.5, 2.0) as f64);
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

pub struct AudioEngine {
    cmd_tx: std::sync::mpsc::Sender<AudioCommand>,
    shutdown: Arc<AtomicBool>,
    spectrum: Arc<SharedSpectrum>,
}

impl AudioEngine {
    pub fn spawn() -> (Self, mpsc::UnboundedReceiver<AudioEvent>) {
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<AudioCommand>();
        let (event_tx, event_rx) = mpsc::unbounded_channel::<AudioEvent>();
        let shutdown = Arc::new(AtomicBool::new(false));
        let shutdown_bg = shutdown.clone();
        let spectrum = Arc::new(SharedSpectrum::new());
        let spectrum_bg = spectrum.clone();

        thread::Builder::new()
            .name("rytm-audio-engine".into())
            .spawn(move || run_audio_thread(cmd_rx, event_tx, shutdown_bg, spectrum_bg))
            .expect("Failed to spawn audio thread");

        (
            Self {
                cmd_tx,
                shutdown,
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
        let _ = self.cmd_tx.send(AudioCommand::Stop);
    }
}

fn run_audio_thread(
    cmd_rx: std::sync::mpsc::Receiver<AudioCommand>,
    event_tx: mpsc::UnboundedSender<AudioEvent>,
    shutdown: Arc<AtomicBool>,
    spectrum: Arc<SharedSpectrum>,
) {
    // Initialize CPAL WASAPI output
    let host = cpal::default_host();
    let device = match host.default_output_device() {
        Some(d) => d,
        None => {
            let _ = event_tx.send(AudioEvent::Error("No audio output device found".into()));
            return;
        }
    };
    let default_cfg = match device.default_output_config() {
        Ok(c) => c,
        Err(e) => {
            let _ = event_tx.send(AudioEvent::Error(format!("Audio config error: {e}")));
            return;
        }
    };

    let out_sr = default_cfg.sample_rate();
    let out_channels = default_cfg.channels() as usize;
    let sample_format = default_cfg.sample_format();
    let stream_cfg: cpal::StreamConfig = default_cfg.into();

    // Shared PCM output ring buffer (interleaved stereo f32 at out_sr)
    let ring: Arc<Mutex<VecDeque<f32>>> = Arc::new(Mutex::new(VecDeque::with_capacity(out_sr as usize)));
    let playing_flag = Arc::new(AtomicBool::new(false));

    let err_fn = move |err| {
        warn!("CPAL audio output error: {err}");
    };

    let build_res = match sample_format {
        cpal::SampleFormat::F32 => {
            let ring_cb = ring.clone();
            let playing_cb = playing_flag.clone();
            device.build_output_stream(
                stream_cfg,
                move |data: &mut [f32], _| {
                    write_output_samples(data, out_channels, &ring_cb, &playing_cb, |s| s);
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::I16 => {
            let ring_cb = ring.clone();
            let playing_cb = playing_flag.clone();
            device.build_output_stream(
                stream_cfg,
                move |data: &mut [i16], _| {
                    write_output_samples(data, out_channels, &ring_cb, &playing_cb, |s| {
                        (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16
                    });
                },
                err_fn,
                None,
            )
        }
        cpal::SampleFormat::U16 => {
            let ring_cb = ring.clone();
            let playing_cb = playing_flag.clone();
            device.build_output_stream(
                stream_cfg,
                move |data: &mut [u16], _| {
                    write_output_samples(data, out_channels, &ring_cb, &playing_cb, |s| {
                        (((s.clamp(-1.0, 1.0) + 1.0) * 0.5) * u16::MAX as f32) as u16
                    });
                },
                err_fn,
                None,
            )
        }
        other => {
            let _ = event_tx.send(AudioEvent::Error(format!(
                "Unsupported audio sample format: {other:?}"
            )));
            return;
        }
    };

    let output_stream = match build_res {
        Ok(s) => s,
        Err(e) => {
            let _ = event_tx.send(AudioEvent::Error(format!("Failed to open audio output: {e}")));
            return;
        }
    };

    let _ = output_stream.play();
    info!("CPAL WASAPI output initialized at {out_sr} Hz ({out_channels} ch, {sample_format:?})");

    let mut dsp = DspProcessor::new(out_sr);
    let mut analyzer = SpectrumAnalyzer::new(out_sr);
    let mut active_deck: Option<Deck> = None;
    let mut next_deck: Option<Deck> = None;
    let mut state = PlaybackState::Stopped;
    let mut active_play_seq: u64 = 0;
    let mut open_gen: u64 = 0;
    let mut pause_while_loading = false;
    let mut play_cancel = Arc::new(AtomicBool::new(false));
    let mut preload_cancel = Arc::new(AtomicBool::new(false));
    let mut speed: f32 = 1.0;
    let mut crossfade_secs: u8 = 0;
    let mut fade_on_pause = false;
    let mut resume_fade_gain: f32 = 1.0;
    let fade_frames = ((out_sr as usize) * 40 / 1000).max(1);
    let resume_fade_step: f32 = 1.0 / fade_frames as f32;
    let mut last_tick = Instant::now();

    let max_ring_samples = (out_sr as usize) / 4 * 2; // ~250ms low-latency buffer
    let mut preload_gen: u64 = 0;
    let mut produced: Vec<f32> = Vec::new();
    let (preloaded_tx, preloaded_rx) = std::sync::mpsc::sync_channel::<(u64, Deck)>(2);
    let (play_opened_tx, play_opened_rx) =
        std::sync::mpsc::sync_channel::<(u64, u64, Result<Deck>)>(2);

    while !shutdown.load(Ordering::Relaxed) {
        while let Ok((req_gen, d)) = preloaded_rx.try_recv() {
            if req_gen == preload_gen {
                next_deck = Some(d);
            }
        }
        while let Ok((req_gen, seq, res)) = play_opened_rx.try_recv() {
            if req_gen != open_gen {
                continue;
            }
            match res {
                Ok(deck) => {
                    dsp.set_track_loudness(deck.loudness_db);
                    let vid = deck.video_id.clone();
                    let dur = deck.duration_ms;
                    let pos = deck.position_ms();
                    let buf = deck.buffer_ratio();
                    active_deck = Some(deck);
                    if pause_while_loading {
                        pause_while_loading = false;
                        state = PlaybackState::Paused;
                        playing_flag.store(false, Ordering::Relaxed);
                    } else {
                        state = PlaybackState::Playing;
                        resume_fade_gain = 1.0;
                        playing_flag.store(true, Ordering::Relaxed);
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
                        let _ = event_tx.send(AudioEvent::StateChanged {
                            state,
                            play_seq: seq,
                        });
                        let _ = event_tx.send(AudioEvent::Error(format!("Playback failed: {e}")));
                    }
                }
            }
        }
        // Drain pending commands non-blocking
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
                    pause_while_loading = false;
                    active_deck = None;
                    next_deck = None;
                    state = PlaybackState::Loading;
                    playing_flag.store(false, Ordering::Relaxed);
                    resume_fade_gain = 1.0;
                    ring.lock().unwrap_or_else(|e| e.into_inner()).clear();
                    let _ = event_tx.send(AudioEvent::StateChanged {
                        state,
                        play_seq: active_play_seq,
                    });

                    let cancel = Arc::new(AtomicBool::new(false));
                    play_cancel = cancel.clone();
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
                    // Open on a background thread so blocking HTTP/Symphonia I/O never stalls the ~250ms ring buffer.
                    if next_deck
                        .as_ref()
                        .map(|d| d.video_id.as_str())
                        != Some(spec.video_id())
                    {
                        preload_cancel.store(true, Ordering::Relaxed);
                        let cancel = Arc::new(AtomicBool::new(false));
                        preload_cancel = cancel.clone();
                        preload_gen = preload_gen.wrapping_add(1);
                        let req_gen = preload_gen;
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
                    next_deck = None;
                }
                AudioCommand::Pause => {
                    if state == PlaybackState::Loading {
                        pause_while_loading = true;
                    } else if state == PlaybackState::Playing {
                        state = PlaybackState::Paused;
                        if fade_on_pause {
                            let mut q = ring.lock().unwrap_or_else(|e| e.into_inner());
                            let avail_frames = q.len() / 2;
                            let n = fade_frames.min(avail_frames);
                            for f in 0..n {
                                let g = 1.0 - (f as f32 / n.max(1) as f32);
                                q[f * 2] *= g;
                                q[f * 2 + 1] *= g;
                            }
                            q.truncate(n * 2);
                        } else {
                            playing_flag.store(false, Ordering::Relaxed);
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
                            ring.lock().unwrap_or_else(|e| e.into_inner()).clear();
                            resume_fade_gain = 0.0;
                        } else {
                            resume_fade_gain = 1.0;
                        }
                        playing_flag.store(true, Ordering::Relaxed);
                        let _ = event_tx.send(AudioEvent::StateChanged {
                            state,
                            play_seq: active_play_seq,
                        });
                    }
                }
                AudioCommand::Seek(ms) => {
                    if let Some(deck) = active_deck.as_mut() {
                        if deck.seek(ms) {
                            ring.lock().unwrap_or_else(|e| e.into_inner()).clear();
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
                AudioCommand::SetVolume(v) => dsp.volume = v.clamp(0.0, 1.5),
                AudioCommand::SetMuted(m) => dsp.muted = m,
                AudioCommand::SetEq(eq) => dsp.set_eq(eq),
                AudioCommand::SetSpeed(s) => speed = s.clamp(0.5, 2.0),
                AudioCommand::SetCrossfade(secs) => crossfade_secs = secs.min(12),
                AudioCommand::SetNormalize(n) => dsp.set_normalize_enabled(n),
                AudioCommand::SetTargetLufs(lufs) => dsp.set_target_lufs(lufs),
                AudioCommand::SetFadeOnPause(enabled) => fade_on_pause = enabled,
                AudioCommand::Stop => {
                    play_cancel.store(true, Ordering::Relaxed);
                    preload_cancel.store(true, Ordering::Relaxed);
                    open_gen = open_gen.wrapping_add(1);
                    preload_gen = preload_gen.wrapping_add(1);
                    pause_while_loading = false;
                    active_deck = None;
                    next_deck = None;
                    state = PlaybackState::Stopped;
                    playing_flag.store(false, Ordering::Relaxed);
                    resume_fade_gain = 1.0;
                    ring.lock().unwrap_or_else(|e| e.into_inner()).clear();
                    let _ = event_tx.send(AudioEvent::StateChanged {
                        state,
                        play_seq: active_play_seq,
                    });
                }
            }
        }

        if state == PlaybackState::Playing {
            let need_frames = {
                let q = ring.lock().unwrap_or_else(|e| e.into_inner());
                max_ring_samples.saturating_sub(q.len()) / 2
            };

            if need_frames > 0 {
                produced.clear();
                produced.reserve(need_frames * 2);
                let mut transitioned_vid: Option<String> = None;
                let mut ended_vid: Option<String> = None;
                let mut failed_info: Option<(String, u64, String)> = None;

                if let Some(deck) = active_deck.as_mut() {
                    let cf_ms = (crossfade_secs as u64) * 1000;
                    for _ in 0..need_frames {
                        let rem_ms = deck.remaining_ms();
                        let in_crossfade = cf_ms > 0
                            && deck.duration_ms > cf_ms
                            && next_deck.is_some()
                            && rem_ms <= cf_ms;

                        match deck.next_resampled_frame(out_sr, speed) {
                            Some((l1, r1)) => {
                                let (ml, mr) = if in_crossfade {
                                    let progress = 1.0 - (rem_ms as f32 / cf_ms as f32);
                                    let (w_out, w_in) = equal_power_crossfade(progress);
                                    if let Some(nd) = next_deck.as_mut() {
                                        if let Some((l2, r2)) = nd.next_resampled_frame(out_sr, speed) {
                                            (l1 * w_out + l2 * w_in, r1 * w_out + r2 * w_in)
                                        } else {
                                            (l1 * w_out, r1 * w_out)
                                        }
                                    } else {
                                        (l1, r1)
                                    }
                                } else {
                                    (l1, r1)
                                };
                                let (mut pl, mut pr) = dsp.process_stereo(ml, mr);
                                if resume_fade_gain < 1.0 {
                                    pl *= resume_fade_gain;
                                    pr *= resume_fade_gain;
                                    resume_fade_gain = (resume_fade_gain + resume_fade_step).min(1.0);
                                }
                                produced.push(pl);
                                produced.push(pr);
                            }
                            None => {
                                if let Some(err) = deck.stream_error.take() {
                                    failed_info = Some((
                                        deck.video_id.clone(),
                                        deck.position_ms(),
                                        err,
                                    ));
                                    break;
                                } else if deck.is_finished() {
                                    if let Some(nd) = next_deck.take() {
                                        transitioned_vid = Some(nd.video_id.clone());
                                        dsp.set_track_loudness(nd.loudness_db);
                                        *deck = nd;
                                        // Immediately pull first frame from new deck (true gapless!)
                                        if let Some((l, r)) = deck.next_resampled_frame(out_sr, speed) {
                                            let (pl, pr) = dsp.process_stereo(l, r);
                                            produced.push(pl);
                                            produced.push(pr);
                                        }
                                        // Break so TransitionedToPreloaded is emitted before any error/end on the new deck.
                                        break;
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
                    let mut q = ring.lock().unwrap_or_else(|e| e.into_inner());
                    q.extend(produced.iter().copied());
                }

                if let Some((vid, pos_ms, error)) = failed_info {
                    active_deck = None;
                    state = PlaybackState::Loading;
                    playing_flag.store(false, Ordering::Relaxed);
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
                    playing_flag.store(false, Ordering::Relaxed);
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
    ring_cb: &Arc<Mutex<VecDeque<f32>>>,
    playing_cb: &Arc<AtomicBool>,
    convert: impl Fn(f32) -> T,
) {
    let zero = convert(0.0);
    if !playing_cb.load(Ordering::Relaxed) {
        data.fill(zero);
        return;
    }
    if let Ok(mut q) = ring_cb.try_lock() {
        let ch = out_channels.max(1);
        let frames = data.len() / ch;
        for f in 0..frames {
            let l = q.pop_front().unwrap_or(0.0);
            let r = q.pop_front().unwrap_or(0.0);
            if ch == 1 {
                data[f] = convert((l + r) * 0.5);
            } else {
                data[f * ch] = convert(l);
                data[f * ch + 1] = convert(r);
                for extra in 2..ch {
                    data[f * ch + extra] = zero;
                }
            }
        }
    } else {
        data.fill(zero);
    }
}
