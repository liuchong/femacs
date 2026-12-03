//! Win32 raw keyboard (`WM_INPUT`) & Text Services Framework (TSF) IME bridge (`C20`).

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use femacs_render_abi::{ImeCandidateRect, InputEvent, InputEventKind};

pub const WIN_MOD_SHIFT: u32 = 1 << 0;
pub const WIN_MOD_CTRL: u32 = 1 << 1;
pub const WIN_MOD_ALT: u32 = 1 << 2;
pub const WIN_MOD_SUPER: u32 = 1 << 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TsfCompositionSpan {
    pub utf16_start: u32,
    pub utf16_end: u32,
}

#[derive(Default)]
pub struct WinTsfBridge {
    pub pending_events: Vec<InputEvent>,
    pub active_preedit: String,
    pub last_candidate_rect: ImeCandidateRect,
}

impl WinTsfBridge {
    pub fn push_raw_key(
        &mut self,
        make_code: u16,
        vkey: u16,
        modifiers: u32,
        is_break: bool,
        timestamp_ns: u64,
    ) {
        self.pending_events.push(InputEvent {
            kind: if is_break {
                InputEventKind::KeyUp as u32
            } else {
                InputEventKind::KeyDown as u32
            },
            timestamp_ns,
            scancode: make_code as u32,
            keycode: vkey as u32,
            modifiers,
            ..InputEvent::default()
        });
    }

    pub fn on_tsf_composition_utf16(&mut self, units: &[u16], commit: bool, timestamp_ns: u64) {
        let text = String::from_utf16_lossy(units);
        if commit {
            self.active_preedit.clear();
        } else {
            self.active_preedit = text.clone();
        }
        let mut ev = InputEvent {
            kind: if commit {
                InputEventKind::ImeCommit as u32
            } else {
                InputEventKind::ImePreedit as u32
            },
            timestamp_ns,
            ..InputEvent::default()
        };
        let bytes = text.as_bytes();
        let n = bytes.len().min(ev.utf8_inline.len());
        ev.utf8_inline[..n].copy_from_slice(&bytes[..n]);
        ev.utf8_len = n as u32;
        self.pending_events.push(ev);
    }

    /// Convert snapshot cursor anchor into Win32 window-relative candidate coordinates.
    pub fn update_candidate_rect(&mut self, rect: ImeCandidateRect, dpi_scale: f32) -> (i32, i32, i32, i32) {
        self.last_candidate_rect = rect;
        let s = dpi_scale.max(1.0);
        (
            (rect.x * s).round() as i32,
            (rect.y * s).round() as i32,
            (rect.w * s).round().max(1.0) as i32,
            (rect.h * s).round().max(1.0) as i32,
        )
    }
}

#[cfg(windows)]
pub fn query_live_modifiers() -> u32 {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    let mut mods = 0u32;
    // SAFETY: `GetKeyState` queries calling thread's synchronous virtual-key state.
    unsafe {
        if GetKeyState(VK_SHIFT.0 as i32) < 0 {
            mods |= WIN_MOD_SHIFT;
        }
        if GetKeyState(VK_CONTROL.0 as i32) < 0 {
            mods |= WIN_MOD_CTRL;
        }
        if GetKeyState(VK_MENU.0 as i32) < 0 {
            mods |= WIN_MOD_ALT;
        }
        if GetKeyState(VK_LWIN.0 as i32) < 0 || GetKeyState(VK_RWIN.0 as i32) < 0 {
            mods |= WIN_MOD_SUPER;
        }
    }
    mods
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win_tsf_bridge_handles_utf16_preedit_commit_and_dpi_candidate_rect() {
        let mut bridge = WinTsfBridge::default();
        bridge.push_raw_key(0x1E, b'A' as u16, WIN_MOD_CTRL, false, 100);
        let preedit: Vec<u16> = "nihao".encode_utf16().collect();
        bridge.on_tsf_composition_utf16(&preedit, false, 200);
        assert_eq!(bridge.active_preedit, "nihao");

        let committed: Vec<u16> = "你好".encode_utf16().collect();
        bridge.on_tsf_composition_utf16(&committed, true, 300);
        assert!(bridge.active_preedit.is_empty());
        assert_eq!(bridge.pending_events.len(), 3);
        let last = &bridge.pending_events[2];
        assert_eq!(
            core::str::from_utf8(&last.utf8_inline[..last.utf8_len as usize]).unwrap(),
            "你好"
        );

        let scaled = bridge.update_candidate_rect(
            ImeCandidateRect {
                x: 100.0,
                y: 200.0,
                w: 20.0,
                h: 24.0,
                valid: 1,
                _pad: 0,
            },
            1.5,
        );
        assert_eq!(scaled, (150, 300, 30, 36));
    }
}
