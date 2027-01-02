use anyhow::{Context, Result, bail};
use rytm_core::RepeatMode;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use tokio::sync::mpsc;
use tracing::{debug, warn};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::{
    AutoRepeatModeChangeRequestedEventArgs, MediaPlaybackAutoRepeatMode, MediaPlaybackStatus,
    MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs,
    ShuffleEnabledChangeRequestedEventArgs, SystemMediaTransportControls,
    SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
    SystemMediaTransportControlsTimelineProperties,
};
use windows::Storage::Streams::{
    DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows_core::{HSTRING, factory};

#[derive(Debug, Clone)]
pub enum SmtcCommand {
    Play,
    Pause,
    Next,
    Previous,
    Stop,
    Seek(u64),
    SetShuffle(bool),
    SetRepeat(RepeatMode),
}

#[derive(Debug, Clone)]
pub struct SmtcMetadata {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub thumbnail_bytes: Option<Vec<u8>>,
}

struct ThumbJob {
    generation: u64,
    bytes: Vec<u8>,
}

struct ThumbWorkerState {
    generation: u64,
    pending: Option<ThumbJob>,
    shutdown: bool,
}

pub struct SmtcController {
    controls: SystemMediaTransportControls,
    token_button: Option<i64>,
    token_seek: Option<i64>,
    token_shuffle: Option<i64>,
    token_repeat: Option<i64>,
    thumb_shared: Arc<(Mutex<ThumbWorkerState>, Condvar)>,
}

impl Drop for SmtcController {
    fn drop(&mut self) {
        {
            let mut st = self
                .thumb_shared
                .0
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            st.shutdown = true;
            st.pending = None;
            self.thumb_shared.1.notify_all();
        }
        if let Some(tok) = self.token_button.take() {
            let _ = self.controls.RemoveButtonPressed(tok);
        }
        if let Some(tok) = self.token_seek.take() {
            let _ = self.controls.RemovePlaybackPositionChangeRequested(tok);
        }
        if let Some(tok) = self.token_shuffle.take() {
            let _ = self.controls.RemoveShuffleEnabledChangeRequested(tok);
        }
        if let Some(tok) = self.token_repeat.take() {
            let _ = self.controls.RemoveAutoRepeatModeChangeRequested(tok);
        }
    }
}

impl SmtcController {
    /// Attaches WinRT SMTC to the main window HWND and registers all OS/FluentFlyout callbacks.
    pub fn attach(hwnd_raw: isize) -> Result<(Self, mpsc::UnboundedReceiver<SmtcCommand>)> {
        if hwnd_raw == 0 {
            bail!("Cannot attach SMTC to null HWND (0)");
        }
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        let interop: ISystemMediaTransportControlsInterop =
            factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()
                .context("Could not get ISystemMediaTransportControlsInterop factory")?;

        let controls: SystemMediaTransportControls = unsafe {
            interop
                .GetForWindow(hwnd)
                .context("ISystemMediaTransportControlsInterop::GetForWindow failed")?
        };

        controls.SetIsEnabled(true)?;
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        controls.SetIsNextEnabled(true)?;
        controls.SetIsPreviousEnabled(true)?;
        controls.SetIsStopEnabled(true)?;
        controls.SetPlaybackStatus(MediaPlaybackStatus::Stopped)?;

        let (tx, rx) = mpsc::unbounded_channel();

        // ButtonPressed (Play/Pause/Next/Previous/Stop)
        let token_button = {
            let tx = tx.clone();
            let handler = TypedEventHandler::<
                SystemMediaTransportControls,
                SystemMediaTransportControlsButtonPressedEventArgs,
            >::new(move |_, args| {
                if let Some(a) = args.as_ref() {
                    if let Ok(btn) = a.Button() {
                        let cmd = match btn {
                            SystemMediaTransportControlsButton::Play => Some(SmtcCommand::Play),
                            SystemMediaTransportControlsButton::Pause => Some(SmtcCommand::Pause),
                            SystemMediaTransportControlsButton::Next => Some(SmtcCommand::Next),
                            SystemMediaTransportControlsButton::Previous => {
                                Some(SmtcCommand::Previous)
                            }
                            SystemMediaTransportControlsButton::Stop => Some(SmtcCommand::Stop),
                            _ => None,
                        };
                        if let Some(c) = cmd {
                            let _ = tx.send(c);
                        }
                    }
                }
                Ok(())
            });
            controls.ButtonPressed(&handler).ok()
        };

        // PlaybackPositionChangeRequested (scrubbing from FluentFlyout / Windows)
        let token_seek = {
            let tx = tx.clone();
            let handler = TypedEventHandler::<
                SystemMediaTransportControls,
                PlaybackPositionChangeRequestedEventArgs,
            >::new(move |_, args| {
                if let Some(a) = args.as_ref() {
                    if let Ok(pos) = a.RequestedPlaybackPosition() {
                        // TimeSpan.Duration is in 100-nanosecond ticks
                        let ms = (pos.Duration.max(0) as u64) / 10_000;
                        let _ = tx.send(SmtcCommand::Seek(ms));
                    }
                }
                Ok(())
            });
            controls.PlaybackPositionChangeRequested(&handler).ok()
        };

        // ShuffleEnabledChangeRequested
        let token_shuffle = {
            let tx = tx.clone();
            let handler = TypedEventHandler::<
                SystemMediaTransportControls,
                ShuffleEnabledChangeRequestedEventArgs,
            >::new(move |_, args| {
                if let Some(a) = args.as_ref() {
                    if let Ok(val) = a.RequestedShuffleEnabled() {
                        let _ = tx.send(SmtcCommand::SetShuffle(val));
                    }
                }
                Ok(())
            });
            controls.ShuffleEnabledChangeRequested(&handler).ok()
        };

        // AutoRepeatModeChangeRequested
        let token_repeat = {
            let tx = tx.clone();
            let handler = TypedEventHandler::<
                SystemMediaTransportControls,
                AutoRepeatModeChangeRequestedEventArgs,
            >::new(move |_, args| {
                if let Some(a) = args.as_ref() {
                    if let Ok(mode) = a.RequestedAutoRepeatMode() {
                        let rep = match mode {
                            MediaPlaybackAutoRepeatMode::List => RepeatMode::All,
                            MediaPlaybackAutoRepeatMode::Track => RepeatMode::One,
                            _ => RepeatMode::Off,
                        };
                        let _ = tx.send(SmtcCommand::SetRepeat(rep));
                    }
                }
                Ok(())
            });
            controls.AutoRepeatModeChangeRequested(&handler).ok()
        };

        let thumb_shared = Arc::new((
            Mutex::new(ThumbWorkerState {
                generation: 0,
                pending: None,
                shutdown: false,
            }),
            Condvar::new(),
        ));
        let worker_shared = thumb_shared.clone();
        let worker_controls = controls.clone();
        thread::Builder::new()
            .name("rytm-smtc-thumb".into())
            .spawn(move || {
                loop {
                    let job = {
                        let mut st = worker_shared.0.lock().unwrap_or_else(|e| e.into_inner());
                        while !st.shutdown && st.pending.is_none() {
                            st = worker_shared.1.wait(st).unwrap_or_else(|e| e.into_inner());
                        }
                        if st.shutdown {
                            break;
                        }
                        st.pending.take()
                    };
                    let Some(job) = job else { continue };
                    let thumb = create_stream_thumbnail(&job.bytes);

                    let still_current = {
                        let st = worker_shared.0.lock().unwrap_or_else(|e| e.into_inner());
                        !st.shutdown && st.generation == job.generation
                    };
                    if !still_current {
                        continue;
                    }
                    if let Ok(updater) = worker_controls.DisplayUpdater() {
                        if let Some(t) = thumb {
                            let _ = updater.SetThumbnail(&t);
                        } else {
                            let _ = updater.SetThumbnail(None);
                        }
                        if let Err(e) = updater.Update() {
                            warn!("SMTC DisplayUpdater::Update (thumbnail) failed: {e}");
                        }
                    }
                }
            })
            .ok();

        debug!("WinRT SMTC attached to HWND {hwnd_raw}");
        Ok((
            Self {
                controls,
                token_button,
                token_seek,
                token_shuffle,
                token_repeat,
                thumb_shared,
            },
            rx,
        ))
    }

    pub fn set_metadata(&self, meta: &SmtcMetadata) {
        let Ok(updater) = self.controls.DisplayUpdater() else {
            return;
        };
        let _ = updater.SetType(MediaPlaybackType::Music);
        if let Ok(music) = updater.MusicProperties() {
            let _ = music.SetTitle(&HSTRING::from(&meta.title));
            let _ = music.SetArtist(&HSTRING::from(&meta.artist));
            let _ = music.SetAlbumTitle(&HSTRING::from(&meta.album));
        }

        // Clear any prior thumbnail synchronously without blocking on StoreAsync().join().
        let _ = updater.SetThumbnail(None);
        if let Err(e) = updater.Update() {
            warn!("SMTC DisplayUpdater::Update failed: {e}");
        }

        // Offload stream encoding + async WinRT joins to the dedicated background helper thread.
        let mut st = self
            .thumb_shared
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        st.generation = st.generation.wrapping_add(1);
        if let Some(bytes) = &meta.thumbnail_bytes {
            st.pending = Some(ThumbJob {
                generation: st.generation,
                bytes: bytes.clone(),
            });
            self.thumb_shared.1.notify_one();
        } else {
            st.pending = None;
        }
    }

    pub fn set_status(&self, playing: bool, stopped: bool) {
        let status = if stopped {
            MediaPlaybackStatus::Stopped
        } else if playing {
            MediaPlaybackStatus::Playing
        } else {
            MediaPlaybackStatus::Paused
        };
        let _ = self.controls.SetPlaybackStatus(status);
    }

    pub fn set_shuffle_repeat(&self, shuffle: bool, repeat: RepeatMode) {
        let _ = self.controls.SetShuffleEnabled(shuffle);
        let mode = match repeat {
            RepeatMode::Off => MediaPlaybackAutoRepeatMode::None,
            RepeatMode::All => MediaPlaybackAutoRepeatMode::List,
            RepeatMode::One => MediaPlaybackAutoRepeatMode::Track,
        };
        let _ = self.controls.SetAutoRepeatMode(mode);
    }

    pub fn set_timeline(&self, position_ms: u64, duration_ms: u64) {
        let Ok(props) = SystemMediaTransportControlsTimelineProperties::new() else {
            return;
        };
        let zero = TimeSpan { Duration: 0 };
        let pos = TimeSpan {
            Duration: i64::try_from(position_ms)
                .unwrap_or(i64::MAX)
                .saturating_mul(10_000),
        };
        let end = TimeSpan {
            Duration: i64::try_from(duration_ms.max(position_ms))
                .unwrap_or(i64::MAX)
                .saturating_mul(10_000),
        };
        let _ = props.SetStartTime(zero);
        let _ = props.SetMinSeekTime(zero);
        let _ = props.SetPosition(pos);
        let _ = props.SetMaxSeekTime(end);
        let _ = props.SetEndTime(end);
        let _ = self.controls.UpdateTimelineProperties(&props);
    }
}

fn create_stream_thumbnail(bytes: &[u8]) -> Option<RandomAccessStreamReference> {
    let stream = InMemoryRandomAccessStream::new().ok()?;
    let writer = DataWriter::CreateDataWriter(&stream).ok()?;
    writer.WriteBytes(bytes).ok()?;
    let _ = writer.StoreAsync().ok()?.join().ok()?;
    let _ = writer.FlushAsync().ok()?.join().ok()?;
    writer.DetachStream().ok()?;
    stream.Seek(0).ok()?;
    RandomAccessStreamReference::CreateFromStream(&stream).ok()
}
