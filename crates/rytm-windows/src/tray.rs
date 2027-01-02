use anyhow::Result;
use rytm_core::AppLanguage;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

const MAX_TOOLTIP_CHARS: usize = 127;
const TOGGLE_DEBOUNCE: Duration = Duration::from_millis(350);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    ToggleShow,
    PlayPause,
    Next,
    Previous,
    ToggleLike,
    ToggleMiniPlayer,
    ToggleDiscord,
    Quit,
}

struct TrayLabels {
    show: &'static str,
    play: &'static str,
    pause: &'static str,
    next: &'static str,
    prev: &'static str,
    like: &'static str,
    unlike: &'static str,
    mini: &'static str,
    discord_on: &'static str,
    discord_off: &'static str,
    quit: &'static str,
}

fn labels_for(lang: AppLanguage) -> TrayLabels {
    match lang {
        AppLanguage::English => TrayLabels {
            show: "Show / Hide RustyYTMusic",
            play: "Play",
            pause: "Pause",
            next: "Next Track",
            prev: "Previous Track",
            like: "Like Track",
            unlike: "Remove Like",
            mini: "Toggle Mini-Player",
            discord_on: "Discord RPC: On",
            discord_off: "Discord RPC: Off",
            quit: "Quit",
        },
        AppLanguage::Czech => TrayLabels {
            show: "Zobrazit / skrýt RustyYTMusic",
            play: "Přehrát",
            pause: "Pozastavit",
            next: "Další skladba",
            prev: "Předchozí skladba",
            like: "Líbí se mi",
            unlike: "Odebrat z oblíbených",
            mini: "Přepnout mini-přehrávač",
            discord_on: "Discord RPC: Zapnuto",
            discord_off: "Discord RPC: Vypnuto",
            quit: "Ukončit",
        },
    }
}

pub struct TrayController {
    tray: TrayIcon,
    item_show: MenuItem,
    item_play_pause: MenuItem,
    item_next: MenuItem,
    item_prev: MenuItem,
    item_like: MenuItem,
    item_mini: MenuItem,
    item_discord: MenuItem,
    item_quit: MenuItem,
    id_show: MenuId,
    id_play_pause: MenuId,
    id_next: MenuId,
    id_prev: MenuId,
    id_like: MenuId,
    id_mini: MenuId,
    id_discord: MenuId,
    id_quit: MenuId,
    lang: AppLanguage,
    is_playing: bool,
    is_liked: bool,
    discord_enabled: bool,
    last_toggle: Mutex<Option<Instant>>,
}

impl TrayController {
    pub fn new() -> Result<Self> {
        let lang = AppLanguage::English;
        let l = labels_for(lang);
        let menu = Menu::new();
        let item_show = MenuItem::new(l.show, true, None);
        let item_play_pause = MenuItem::new(l.play, true, None);
        let item_next = MenuItem::new(l.next, true, None);
        let item_prev = MenuItem::new(l.prev, true, None);
        let item_like = MenuItem::new(l.like, true, None);
        let item_mini = MenuItem::new(l.mini, true, None);
        let item_discord = MenuItem::new(l.discord_off, true, None);
        let item_quit = MenuItem::new(l.quit, true, None);

        let id_show = item_show.id().clone();
        let id_play_pause = item_play_pause.id().clone();
        let id_next = item_next.id().clone();
        let id_prev = item_prev.id().clone();
        let id_like = item_like.id().clone();
        let id_mini = item_mini.id().clone();
        let id_discord = item_discord.id().clone();
        let id_quit = item_quit.id().clone();

        menu.append(&item_show)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&item_play_pause)?;
        menu.append(&item_prev)?;
        menu.append(&item_next)?;
        menu.append(&item_like)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&item_mini)?;
        menu.append(&item_discord)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&item_quit)?;

        let icon = generate_ytm_red_icon(32)?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip("Rusty YouTube Music")
            .with_icon(icon)
            .build()?;

        Ok(Self {
            tray,
            item_show,
            item_play_pause,
            item_next,
            item_prev,
            item_like,
            item_mini,
            item_discord,
            item_quit,
            id_show,
            id_play_pause,
            id_next,
            id_prev,
            id_like,
            id_mini,
            id_discord,
            id_quit,
            lang,
            is_playing: false,
            is_liked: false,
            discord_enabled: false,
            last_toggle: Mutex::new(None),
        })
    }

    fn refresh_labels(&self) {
        let l = labels_for(self.lang);
        self.item_show.set_text(l.show);
        self.item_play_pause
            .set_text(if self.is_playing { l.pause } else { l.play });
        self.item_next.set_text(l.next);
        self.item_prev.set_text(l.prev);
        self.item_like
            .set_text(if self.is_liked { l.unlike } else { l.like });
        self.item_mini.set_text(l.mini);
        self.item_discord.set_text(if self.discord_enabled {
            l.discord_on
        } else {
            l.discord_off
        });
        self.item_quit.set_text(l.quit);
    }

    pub fn set_language(&mut self, lang: AppLanguage) {
        if self.lang != lang {
            self.lang = lang;
            self.refresh_labels();
        }
    }

    pub fn set_tooltip(&self, tooltip: &str) {
        let truncated: String = tooltip.chars().take(MAX_TOOLTIP_CHARS).collect();
        let _ = self.tray.set_tooltip(Some(truncated));
    }

    pub fn set_playing(&mut self, playing: bool) {
        if self.is_playing != playing {
            self.is_playing = playing;
            let l = labels_for(self.lang);
            self.item_play_pause
                .set_text(if playing { l.pause } else { l.play });
        }
    }

    pub fn set_liked(&mut self, liked: bool) {
        if self.is_liked != liked {
            self.is_liked = liked;
            let l = labels_for(self.lang);
            self.item_like
                .set_text(if liked { l.unlike } else { l.like });
        }
    }

    pub fn set_discord_enabled(&mut self, enabled: bool) {
        if self.discord_enabled != enabled {
            self.discord_enabled = enabled;
            let l = labels_for(self.lang);
            self.item_discord
                .set_text(if enabled { l.discord_on } else { l.discord_off });
        }
    }

    /// Non-blocking poll for tray menu / click events (called on UI tick).
    pub fn poll_events(&self) -> Vec<TrayCommand> {
        let mut cmds = Vec::new();
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == self.id_show {
                cmds.push(TrayCommand::ToggleShow);
            } else if ev.id == self.id_play_pause {
                cmds.push(TrayCommand::PlayPause);
            } else if ev.id == self.id_next {
                cmds.push(TrayCommand::Next);
            } else if ev.id == self.id_prev {
                cmds.push(TrayCommand::Previous);
            } else if ev.id == self.id_like {
                cmds.push(TrayCommand::ToggleLike);
            } else if ev.id == self.id_mini {
                cmds.push(TrayCommand::ToggleMiniPlayer);
            } else if ev.id == self.id_discord {
                cmds.push(TrayCommand::ToggleDiscord);
            } else if ev.id == self.id_quit {
                cmds.push(TrayCommand::Quit);
            }
        }
        let mut saw_double_click = false;
        let mut saw_single_click = false;
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            match ev {
                TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } => {
                    saw_double_click = true;
                }
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } => {
                    saw_single_click = true;
                }
                _ => {}
            }
        }
        if saw_double_click || saw_single_click {
            cmds.push(TrayCommand::ToggleShow);
        }

        // Collapse duplicate ToggleShow events in the same poll cycle and debounce rapid
        // Click+DoubleClick sequences so a double-click never toggles show->hide immediately.
        let now = Instant::now();
        let mut emitted_toggle = false;
        let mut last_toggle = self.last_toggle.lock().unwrap_or_else(|e| e.into_inner());
        cmds.retain(|c| {
            if *c == TrayCommand::ToggleShow {
                if emitted_toggle {
                    return false;
                }
                if let Some(prev) = *last_toggle {
                    if now.duration_since(prev) < TOGGLE_DEBOUNCE {
                        return false;
                    }
                }
                emitted_toggle = true;
                *last_toggle = Some(now);
            }
            true
        });
        drop(last_toggle);
        cmds
    }
}

/// Procedurally renders a crisp 32x32 YTMusic-inspired red circle with white ring & play triangle.
pub fn generate_ytm_red_icon(size: u32) -> Result<Icon> {
    let rgba = generate_ytm_rgba(size);
    Ok(Icon::from_rgba(rgba, size, size)?)
}

pub fn generate_ytm_rgba(size: u32) -> Vec<u8> {
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let cx = size as f32 * 0.5;
    let cy = size as f32 * 0.5;
    let r_outer = size as f32 * 0.46;
    let r_ring_out = size as f32 * 0.30;
    let r_ring_in = size as f32 * 0.25;

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let idx = ((y * size + x) * 4) as usize;

            if dist <= r_outer {
                // Red background circle (#FF0000)
                let mut r = 255u8;
                let mut g = 0u8;
                let mut b = 0u8;
                let alpha = ((r_outer - dist).clamp(0.0, 1.0) * 255.0) as u8;

                // White inner ring
                if dist >= r_ring_in && dist <= r_ring_out {
                    r = 255;
                    g = 255;
                    b = 255;
                }

                // White play triangle centered slightly right
                let tx = dx / (size as f32 * 0.18);
                let ty = dy / (size as f32 * 0.18);
                if tx >= -0.45 && tx <= 0.75 {
                    let half_h = (0.75 - tx) * 0.58;
                    if ty.abs() <= half_h {
                        r = 255;
                        g = 255;
                        b = 255;
                    }
                }

                rgba[idx] = r;
                rgba[idx + 1] = g;
                rgba[idx + 2] = b;
                rgba[idx + 3] = alpha;
            }
        }
    }
    rgba
}
