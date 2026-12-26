use discord_rich_presence::{DiscordIpc, DiscordIpcClient, activity};
use std::sync::mpsc;
use std::thread;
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
}

#[derive(Clone)]
pub struct DiscordPresence {
    tx: mpsc::Sender<PresenceUpdate>,
}

impl DiscordPresence {
    pub fn spawn(initially_enabled: bool) -> Self {
        let (tx, rx) = mpsc::channel::<PresenceUpdate>();
        thread::Builder::new()
            .name("rytm-discord-rpc".into())
            .spawn(move || {
                let mut enabled = initially_enabled;
                let mut client: Option<DiscordIpcClient> = None;
                let mut last_connect_attempt: Option<Instant> = None;

                while let Ok(msg) = rx.recv() {
                    if let PresenceUpdate::SetEnabled(flag) = msg {
                        enabled = flag;
                        if !enabled {
                            if let Some(mut c) = client.take() {
                                let _ = c.clear_activity();
                                let _ = c.close();
                            }
                        }
                        last_connect_attempt = None;
                        continue;
                    }

                    if !enabled {
                        continue;
                    }

                    if matches!(msg, PresenceUpdate::Clear) {
                        if let Some(c) = client.as_mut() {
                            let _ = c.clear_activity();
                        }
                        continue;
                    }

                    // Lazy connect to Discord IPC with 30s cooldown when Discord is closed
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
                            last_connect_attempt = None;
                        } else {
                            debug!("Discord IPC unavailable (Discord not running)");
                            continue;
                        }
                    }

                    if let Some(c) = client.as_mut() {
                        let res = match &msg {
                            PresenceUpdate::Playing {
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
                                let details = clamp_discord_field(title, "Playing Music");
                                let raw_state = if album.is_empty() {
                                    format!("by {artist}")
                                } else {
                                    format!("{artist} • {album}")
                                };
                                let state_txt = clamp_discord_field(&raw_state, "YouTube Music");
                                let mut ts = activity::Timestamps::new().start(start);
                                if let Some(e) = end {
                                    ts = ts.end(e);
                                }
                                let mut assets = activity::Assets::new()
                                    .large_text("Rusty YouTube Music");
                                if let Some(url) = thumbnail_url {
                                    assets = assets.large_image(url.as_str());
                                }
                                let act = activity::Activity::new()
                                    .activity_type(activity::ActivityType::Listening)
                                    .details(details.as_str())
                                    .state(state_txt.as_str())
                                    .timestamps(ts)
                                    .assets(assets);
                                c.set_activity(act)
                            }
                            PresenceUpdate::Paused {
                                title,
                                artist,
                                thumbnail_url,
                            } => {
                                let details = clamp_discord_field(title, "Paused");
                                let state_txt =
                                    clamp_discord_field(&format!("Paused • {artist}"), "Paused");
                                let mut assets = activity::Assets::new()
                                    .large_text("Rusty YouTube Music");
                                if let Some(url) = thumbnail_url {
                                    assets = assets.large_image(url.as_str());
                                }
                                let act = activity::Activity::new()
                                    .activity_type(activity::ActivityType::Listening)
                                    .details(details.as_str())
                                    .state(state_txt.as_str())
                                    .assets(assets);
                                c.set_activity(act)
                            }
                            _ => Ok(()),
                        };
                        if res.is_err() {
                            client = None; // retry after cooldown
                        }
                    }
                }
            })
            .ok();

        Self { tx }
    }

    pub fn update(&self, msg: PresenceUpdate) {
        let _ = self.tx.send(msg);
    }
}
