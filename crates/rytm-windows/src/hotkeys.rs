use anyhow::Result;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::collections::HashMap;
use tracing::{debug, warn};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyCommand {
    PlayPause,
    Next,
    Previous,
    Like,
    ToggleMiniPlayer,
}

pub struct HotkeyManager {
    manager: GlobalHotKeyManager,
    map: HashMap<u32, HotkeyCommand>,
    registered: Vec<HotKey>,
    conflicts: Vec<String>,
    enabled: bool,
}

fn default_bindings() -> [(HotKey, HotkeyCommand, &'static str); 5] {
    let mods = Some(Modifiers::CONTROL | Modifiers::ALT);
    [
        (HotKey::new(mods, Code::KeyP), HotkeyCommand::PlayPause, "Play/Pause (Ctrl+Alt+P)"),
        (HotKey::new(mods, Code::ArrowRight), HotkeyCommand::Next, "Next (Ctrl+Alt+Right)"),
        (HotKey::new(mods, Code::ArrowLeft), HotkeyCommand::Previous, "Previous (Ctrl+Alt+Left)"),
        (HotKey::new(mods, Code::KeyL), HotkeyCommand::Like, "Like (Ctrl+Alt+L)"),
        (HotKey::new(mods, Code::KeyM), HotkeyCommand::ToggleMiniPlayer, "Mini-Player (Ctrl+Alt+M)"),
    ]
}

fn media_key_bindings() -> [(HotKey, HotkeyCommand, &'static str); 3] {
    [
        (HotKey::new(None, Code::MediaPlayPause), HotkeyCommand::PlayPause, "MediaPlayPause"),
        (HotKey::new(None, Code::MediaTrackNext), HotkeyCommand::Next, "MediaTrackNext"),
        (HotKey::new(None, Code::MediaTrackPrevious), HotkeyCommand::Previous, "MediaTrackPrevious"),
    ]
}

impl HotkeyManager {
    pub fn register_defaults() -> Result<Self> {
        let manager = GlobalHotKeyManager::new()?;
        let mut this = Self {
            manager,
            map: HashMap::new(),
            registered: Vec::new(),
            conflicts: Vec::new(),
            enabled: false,
        };
        this.register_all();
        this.enabled = true;
        Ok(this)
    }

    fn register_all(&mut self) {
        self.map.clear();
        self.registered.clear();
        self.conflicts.clear();

        for (hk, cmd, label) in default_bindings() {
            match self.manager.register(hk) {
                Ok(()) => {
                    self.map.insert(hk.id(), cmd);
                    self.registered.push(hk);
                }
                Err(e) => {
                    let msg = format!("{label}: {e}");
                    warn!("Could not register global hotkey {msg}");
                    self.conflicts.push(msg);
                }
            }
        }

        // Best-effort hardware media keys (often claimed by SMTC; never fail manager or pollute conflicts).
        for (hk, cmd, label) in media_key_bindings() {
            match self.manager.register(hk) {
                Ok(()) => {
                    self.map.insert(hk.id(), cmd);
                    self.registered.push(hk);
                }
                Err(e) => {
                    debug!("Skipped hardware media key {label} (likely handled by SMTC): {e}");
                }
            }
        }
    }

    fn unregister_all(&mut self) {
        for hk in self.registered.drain(..) {
            if let Err(e) = self.manager.unregister(hk) {
                debug!("Failed to unregister global hotkey {}: {e}", hk.id());
            }
        }
        self.map.clear();
        self.conflicts.clear();
        while GlobalHotKeyEvent::receiver().try_recv().is_ok() {}
    }

    /// Enables or disables global hotkeys, unregistering bindings when disabled and re-registering
    /// when re-enabled.
    pub fn set_enabled(&mut self, enabled: bool) {
        if self.enabled == enabled {
            return;
        }
        if enabled {
            while GlobalHotKeyEvent::receiver().try_recv().is_ok() {}
            self.register_all();
            self.enabled = true;
        } else {
            self.enabled = false;
            self.unregister_all();
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Returns human-readable conflict messages for default hotkeys that failed to register.
    pub fn conflicts(&self) -> &[String] {
        &self.conflicts
    }

    pub fn poll_events(&self) -> Vec<HotkeyCommand> {
        let mut out = Vec::new();
        while let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
            if self.enabled && ev.state == HotKeyState::Pressed {
                if let Some(&cmd) = self.map.get(&ev.id) {
                    out.push(cmd);
                }
            }
        }
        out
    }
}

impl Drop for HotkeyManager {
    fn drop(&mut self) {
        self.unregister_all();
    }
}
