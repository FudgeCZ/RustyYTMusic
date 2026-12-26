use anyhow::{Context, Result};
use rytm_core::RepeatMode;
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

pub struct SmtcController {
    controls: SystemMediaTransportControls,
}

impl SmtcController {
    /// Attaches WinRT SMTC to the main window HWND and registers all OS/FluentFlyout callbacks.
    pub fn attach(hwnd_raw: isize) -> Result<(Self, mpsc::UnboundedReceiver<SmtcCommand>)> {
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
        {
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
            let _ = controls.ButtonPressed(&handler);
        }

        // PlaybackPositionChangeRequested (scrubbing from FluentFlyout / Windows)
        {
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
            let _ = controls.PlaybackPositionChangeRequested(&handler);
        }

        // ShuffleEnabledChangeRequested
        {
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
            let _ = controls.ShuffleEnabledChangeRequested(&handler);
        }

        // AutoRepeatModeChangeRequested
        {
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
            let _ = controls.AutoRepeatModeChangeRequested(&handler);
        }

        debug!("WinRT SMTC attached to HWND {hwnd_raw}");
        Ok((Self { controls }, rx))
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

        if let Some(bytes) = &meta.thumbnail_bytes {
            if let Some(thumb) = create_stream_thumbnail(bytes) {
                let _ = updater.SetThumbnail(&thumb);
            } else {
                let _ = updater.SetThumbnail(None);
            }
        } else {
            let _ = updater.SetThumbnail(None);
        }
        if let Err(e) = updater.Update() {
            warn!("SMTC DisplayUpdater::Update failed: {e}");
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
            Duration: (position_ms as i64).saturating_mul(10_000),
        };
        let end = TimeSpan {
            Duration: (duration_ms.max(position_ms) as i64).saturating_mul(10_000),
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
    let _ = writer.StoreAsync().ok()?.join();
    let _ = writer.FlushAsync().ok()?.join();
    let _ = writer.DetachStream();
    let _ = stream.Seek(0);
    RandomAccessStreamReference::CreateFromStream(&stream).ok()
}
