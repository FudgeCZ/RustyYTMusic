use discord_rich_presence::{DiscordIpc, DiscordIpcClient, activity};
use rytm_core::DiscordRpcFormat;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tracing::debug;

// Public YouTube Music / RustyYTMusic Discord Application ID
const DEFAULT_DISCORD_APP_ID: &str = "1315826842102685767";
const CONNECT_COOLDOWN: Duration = Duration::from_secs(30);

fn clamp_discord_field(s: &str, fallback: &str) -> String {
    let trimmed = s.trim();
    let src = if trimmed.chars().count() < 2 {
        fallback
    } else {
        trimmed
    };
    let mut out = String::new();
    for ch in src.chars().take(128) {
        out.push(ch);
    }
    if out.chars().count() < 2 {
        "  ".to_string()
    } else {
        out
    }
}

fn valid_thumbnail_url(url: &Option<String>) -> Option<&str> {
    url.as_deref()
        .filter(|u| u.starts_with("https://") && u.len() <= 256)
}

#[derive(Debug, Clone)]
pub enum PresenceUpdate {
    Playing {
        title: String,
        artist: String,
        album: String,
        thumbnail_url: Option<String>,
        elapsed_secs: u64,
        duration_secs: u64,
    },
    Paused {
        title: String,
        artist: String,
        thumbnail_url: Option<String>,
    },
    Clear,
    SetEnabled(bool),
    SetFormat(DiscordRpcFormat),
}

#[derive(Debug, Clone)]
enum PresenceSlot {
    Playing {
        title: String,
        artist: String,
        album: String,
        thumbnail_url: Option<String>,
        elapsed_secs: u64,
        duration_secs: u64,
    },
    Paused {
        title: String,
        artist: String,
        thumbnail_url: Option<String>,
    },
    Clear,
}

#[derive(Default)]
struct PendingState {
    enabled: Option<bool>,
    format: Option<DiscordRpcFormat>,
    /// Coalesced latest presence update (prevents unbounded queue & stale bursts on reconnect).
    latest: Option<PresenceSlot>,
    shutdown: bool,
}

struct DiscordInner {
    shared: Arc<(Mutex<PendingState>, Condvar)>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Drop for DiscordInner {
    fn drop(&mut self) {
        {
            let mut st = self.shared.0.lock().unwrap_or_else(|e| e.into_inner());
            st.shutdown = true;
            self.shared.1.notify_all();
        }
        if let Some(handle) = self
            .worker
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            let _ = handle.join();
        }
    }
}

#[derive(Clone)]
pub struct DiscordPresence {
    inner: Arc<DiscordInner>,
}

fn format_playing(
    format: DiscordRpcFormat,
    title: &str,
    artist: &str,
    album: &str,
) -> (String, String) {
    match format {
        DiscordRpcFormat::TitleAndArtist => (
            clamp_discord_field(title, "Playing Music"),
            clamp_discord_field(artist, "YouTube Music"),
        ),
        DiscordRpcFormat::TitleAlbumArtist => {
            let raw_state = if album.trim().is_empty() {
                format!("by {artist}")
            } else {
                format!("{artist} • {album}")
            };
            (
                clamp_discord_field(title, "Playing Music"),
                clamp_discord_field(&raw_state, "YouTube Music"),
            )
        }
        DiscordRpcFormat::Compact => (
            clamp_discord_field(&format!("{title} — {artist}"), "Playing Music"),
            "YouTube Music".to_string(),
        ),
    }
}

fn format_paused(format: DiscordRpcFormat, title: &str, artist: &str) -> (String, String) {
    match format {
        DiscordRpcFormat::Compact => (
            clamp_discord_field(&format!("{title} — {artist}"), "Paused"),
            "Paused".to_string(),
        ),
        DiscordRpcFormat::TitleAndArtist | DiscordRpcFormat::TitleAlbumArtist => (
            clamp_discord_field(title, "Paused"),
            clamp_discord_field(&format!("Paused • {artist}"), "Paused"),
        ),
    }
}

fn send_presence(
    client: &mut DiscordIpcClient,
    slot: &PresenceSlot,
    format: DiscordRpcFormat,
) -> Result<(), Box<dyn std::error::Error>> {
    match slot {
        PresenceSlot::Playing {
            title,
            artist,
            album,
            thumbnail_url,
            elapsed_secs,
            duration_secs,
        } => {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let start = now - (*elapsed_secs as i64);
            let end = if *duration_secs > 0 {
                Some(start + (*duration_secs as i64))
            } else {
                None
            };
            let (details, state_txt) = format_playing(format, title, artist, album);
            let mut ts = activity::Timestamps::new().start(start);
            if let Some(e) = end {
                ts = ts.end(e);
            }
            let mut assets = activity::Assets::new().large_text("Rusty YouTube Music");
            if let Some(url) = valid_thumbnail_url(thumbnail_url) {
                assets = assets.large_image(url);
            }
            let act = activity::Activity::new()
                .activity_type(activity::ActivityType::Listening)
                .details(details.as_str())
                .state(state_txt.as_str())
                .timestamps(ts)
                .assets(assets);
            client.set_activity(act).map_err(Into::into)
        }
        PresenceSlot::Paused {
            title,
            artist,
            thumbnail_url,
        } => {
            let (details, state_txt) = format_paused(format, title, artist);
            let mut assets = activity::Assets::new().large_text("Rusty YouTube Music");
            if let Some(url) = valid_thumbnail_url(thumbnail_url) {
                assets = assets.large_image(url);
            }
            let act = activity::Activity::new()
                .activity_type(activity::ActivityType::Listening)
                .details(details.as_str())
                .state(state_txt.as_str())
                .assets(assets);
            client.set_activity(act).map_err(Into::into)
        }
        PresenceSlot::Clear => client.clear_activity().map_err(Into::into),
    }
}

impl DiscordPresence {
    pub fn spawn(initially_enabled: bool) -> Self {
        let shared = Arc::new((Mutex::new(PendingState::default()), Condvar::new()));
        let worker_shared = shared.clone();

        let handle = thread::Builder::new()
            .name("rytm-discord-rpc".into())
            .spawn(move || {
                let mut enabled = initially_enabled;
                let mut format = DiscordRpcFormat::default();
                let mut client: Option<DiscordIpcClient> = None;
                let mut last_connect_attempt: Option<Instant> = None;
                let mut last_presence: Option<PresenceSlot> = None;

                loop {
                    let (new_enabled, new_format, slot, shutdown) = {
                        let mut guard =
                            worker_shared.0.lock().unwrap_or_else(|e| e.into_inner());
                        while !guard.shutdown
                            && guard.enabled.is_none()
                            && guard.format.is_none()
                            && guard.latest.is_none()
                        {
                            guard = worker_shared.1.wait(guard).unwrap_or_else(|e| e.into_inner());
                        }
                        let taken = (
                            guard.enabled.take(),
                            guard.format.take(),
                            guard.latest.take(),
                            guard.shutdown,
                        );
                        taken
                    };

                    if shutdown {
                        if let Some(mut c) = client.take() {
                            let _ = c.clear_activity();
                            let _ = c.close();
                        }
                        break;
                    }

                    if let Some(flag) = new_enabled {
                        let was_enabled = enabled;
                        enabled = flag;
                        if !enabled {
                            if let Some(mut c) = client.take() {
                                let _ = c.clear_activity();
                                let _ = c.close();
                            }
                            last_presence = None;
                        } else if !was_enabled {
                            last_connect_attempt = None;
                        }
                    }

                    let format_changed = if let Some(fmt) = new_format {
                        let changed = fmt != format;
                        format = fmt;
                        changed
                    } else {
                        false
                    };

                    if !enabled {
                        continue;
                    }

                    let active_slot = if slot.is_some() {
                        slot
                    } else if format_changed {
                        last_presence.clone()
                    } else {
                        None
                    };

                    let Some(active_slot) = active_slot else {
                        continue;
                    };

                    if matches!(active_slot, PresenceSlot::Clear) {
                        last_presence = None;
                        if let Some(c) = client.as_mut() {
                            if c.clear_activity().is_err() {
                                if let Some(mut old) = client.take() {
                                    let _ = old.close();
                                }
                            }
                        }
                        continue;
                    }

                    last_presence = Some(active_slot.clone());

                    // Lazy connect to Discord IPC with 30s cooldown strictly kept until set_activity() succeeds.
                    if client.is_none() {
                        if last_connect_attempt
                            .map(|t| t.elapsed() < CONNECT_COOLDOWN)
                            .unwrap_or(false)
                        {
                            continue;
                        }
                        last_connect_attempt = Some(Instant::now());
                        let mut c = DiscordIpcClient::new(DEFAULT_DISCORD_APP_ID);
                        if c.connect().is_ok() {
                            client = Some(c);
                        } else {
                            debug!("Discord IPC unavailable (Discord not running)");
                            continue;
                        }
                    }

                    if let Some(c) = client.as_mut() {
                        match send_presence(c, &active_slot, format) {
                            Ok(()) => {
                                // Only clear cooldown once set_activity() actually succeeds.
                                last_connect_attempt = None;
                            }
                            Err(e) => {
                                debug!("Discord RPC set_activity failed: {e}");
                                if let Some(mut old) = client.take() {
                                    let _ = old.close();
                                }
                                // Keep last_connect_attempt so 30s cooldown prevents 1 Hz reconnect loop.
                            }
                        }
                    }
                }
            })
            .ok();

        Self {
            inner: Arc::new(DiscordInner {
                shared,
                worker: Mutex::new(handle),
            }),
        }
    }

    pub fn update(&self, msg: PresenceUpdate) {
        let mut st = self.inner.shared.0.lock().unwrap_or_else(|e| e.into_inner());
        match msg {
            PresenceUpdate::Playing {
                title,
                artist,
                album,
                thumbnail_url,
                elapsed_secs,
                duration_secs,
            } => {
                st.latest = Some(PresenceSlot::Playing {
                    title,
                    artist,
                    album,
                    thumbnail_url,
                    elapsed_secs,
                    duration_secs,
                });
            }
            PresenceUpdate::Paused {
                title,
                artist,
                thumbnail_url,
            } => {
                st.latest = Some(PresenceSlot::Paused {
                    title,
                    artist,
                    thumbnail_url,
                });
            }
            PresenceUpdate::Clear => {
                st.latest = Some(PresenceSlot::Clear);
            }
            PresenceUpdate::SetEnabled(flag) => {
                st.enabled = Some(flag);
                if !flag {
                    st.latest = None;
                }
            }
            PresenceUpdate::SetFormat(fmt) => {
                st.format = Some(fmt);
            }
        }
        self.inner.shared.1.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discord_formats_render_correctly() {
        let (d1, s1) = format_playing(DiscordRpcFormat::TitleAndArtist, "Track", "Artist", "Album");
        assert_eq!(d1, "Track");
        assert_eq!(s1, "Artist");

        let (d2, s2) = format_playing(DiscordRpcFormat::TitleAlbumArtist, "Track", "Artist", "Album");
        assert_eq!(d2, "Track");
        assert_eq!(s2, "Artist • Album");

        let (d3, s3) = format_playing(DiscordRpcFormat::Compact, "Track", "Artist", "Album");
        assert_eq!(d3, "Track — Artist");
        assert_eq!(s3, "YouTube Music");
    }

    #[test]
    fn discord_thumbnail_url_validation() {
        assert!(valid_thumbnail_url(&Some("https://lh3.googleusercontent.com/abc".into())).is_some());
        assert!(valid_thumbnail_url(&Some("http://insecure.example/a.jpg".into())).is_none());
        let long = format!("https://example.com/{}", "a".repeat(260));
        assert!(valid_thumbnail_url(&Some(long)).is_none());
    }
}
