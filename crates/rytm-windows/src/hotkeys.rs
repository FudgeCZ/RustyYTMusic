use anyhow::Result;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::collections::HashMap;
use tracing::warn;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyCommand {
    PlayPause,
    Next,
    Previous,
    Like,
    ToggleMiniPlayer,
}

pub struct HotkeyManager {
    _manager: GlobalHotKeyManager,
    map: HashMap<u32, HotkeyCommand>,
}

impl HotkeyManager {
    pub fn register_defaults() -> Result<Self> {
        let manager = GlobalHotKeyManager::new()?;
        let mut map = HashMap::new();
        let mods = Some(Modifiers::CONTROL | Modifiers::ALT);

        let bindings = [
            (HotKey::new(mods, Code::KeyP), HotkeyCommand::PlayPause),
            (HotKey::new(mods, Code::ArrowRight), HotkeyCommand::Next),
            (HotKey::new(mods, Code::ArrowLeft), HotkeyCommand::Previous),
            (HotKey::new(mods, Code::KeyL), HotkeyCommand::Like),
            (HotKey::new(mods, Code::KeyM), HotkeyCommand::ToggleMiniPlayer),
        ];

        for (hk, cmd) in bindings {
            if let Err(e) = manager.register(hk) {
                warn!("Could not register global hotkey for {:?}: {e}", cmd);
            } else {
                map.insert(hk.id(), cmd);
            }
        }

        Ok(Self {
            _manager: manager,
            map,
        })
    }

    pub fn poll_events(&self) -> Vec<HotkeyCommand> {
        let mut out = Vec::new();
        while let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
            if ev.state == HotKeyState::Pressed {
                if let Some(&cmd) = self.map.get(&ev.id) {
                    out.push(cmd);
                }
            }
        }
        out
    }
}
