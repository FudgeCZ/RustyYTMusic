use anyhow::Result;
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    ToggleShow,
    PlayPause,
    Next,
    Previous,
    ToggleMiniPlayer,
    Quit,
}

pub struct TrayController {
    _tray: TrayIcon,
    id_show: MenuId,
    id_play_pause: MenuId,
    id_next: MenuId,
    id_prev: MenuId,
    id_mini: MenuId,
    id_quit: MenuId,
}

impl TrayController {
    pub fn new() -> Result<Self> {
        let menu = Menu::new();
        let show = MenuItem::new("Show / Hide RustyYTMusic", true, None);
        let play_pause = MenuItem::new("Play / Pause", true, None);
        let next = MenuItem::new("Next Track", true, None);
        let prev = MenuItem::new("Previous Track", true, None);
        let mini = MenuItem::new("Toggle Mini-Player", true, None);
        let quit = MenuItem::new("Quit", true, None);

        let id_show = show.id().clone();
        let id_play_pause = play_pause.id().clone();
        let id_next = next.id().clone();
        let id_prev = prev.id().clone();
        let id_mini = mini.id().clone();
        let id_quit = quit.id().clone();

        menu.append(&show)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&play_pause)?;
        menu.append(&prev)?;
        menu.append(&next)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&mini)?;
        menu.append(&PredefinedMenuItem::separator())?;
        menu.append(&quit)?;

        let icon = generate_ytm_red_icon(32)?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip("Rusty YouTube Music")
            .with_icon(icon)
            .build()?;

        Ok(Self {
            _tray: tray,
            id_show,
            id_play_pause,
            id_next,
            id_prev,
            id_mini,
            id_quit,
        })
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
            } else if ev.id == self.id_mini {
                cmds.push(TrayCommand::ToggleMiniPlayer);
            } else if ev.id == self.id_quit {
                cmds.push(TrayCommand::Quit);
            }
        }
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                cmds.push(TrayCommand::ToggleShow);
            }
        }
        // Collapse duplicate ToggleShow events in the same poll cycle (prevents show->hide flicker)
        let mut saw_toggle = false;
        cmds.retain(|c| {
            if *c == TrayCommand::ToggleShow {
                if saw_toggle {
                    return false;
                }
                saw_toggle = true;
            }
            true
        });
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
