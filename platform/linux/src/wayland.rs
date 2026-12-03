//! Pure-Rust Wayland wire client & protocol state machine (`C19`).
//!
//! Covers `wl_display`, `wl_registry`, `wl_compositor`, `wl_surface`, `wl_seat`,
//! `wl_keyboard`, `wl_pointer`, `wl_data_device_manager`, `xdg_wm_base`/`xdg_toplevel`,
//! `zxdg_decoration_manager_v1`, `zwp_text_input_v3`, `wp_fractional_scale_manager_v1`,
//! `wp_presentation`, `wp_color_manager_v1`, and `xdg_activation_v1`.

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use std::collections::HashMap;

use femacs_render_abi::{ImeCandidateRect, InputEvent, InputEventKind};

pub const WL_DISPLAY_ID: u32 = 1;
pub const WL_DISPLAY_SYNC_OP: u16 = 0;
pub const WL_DISPLAY_GET_REGISTRY_OP: u16 = 1;
pub const WL_REGISTRY_BIND_OP: u16 = 0;
pub const WL_COMPOSITOR_CREATE_SURFACE_OP: u16 = 0;
pub const WL_SURFACE_COMMIT_OP: u16 = 6;
pub const XDG_WM_BASE_GET_XDG_SURFACE_OP: u16 = 2;
pub const XDG_WM_BASE_PONG_OP: u16 = 3;
pub const ZWP_TEXT_INPUT_V3_ENABLE_OP: u16 = 0;
pub const ZWP_TEXT_INPUT_V3_SET_CURSOR_RECT_OP: u16 = 4;
pub const ZWP_TEXT_INPUT_V3_COMMIT_OP: u16 = 7;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaylandGlobal {
    pub name: u32,
    pub interface: String,
    pub version: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaylandCapabilities {
    pub compositor: bool,
    pub xdg_shell: bool,
    pub server_decorations: bool,
    pub text_input_v3: bool,
    pub fractional_scale_v1: bool,
    pub presentation_time: bool,
    pub color_management_v1: bool,
    pub xdg_activation_v1: bool,
    pub clipboard_data_device: bool,
}

/// Encode one big-endian/host-endian 8-byte aligned Wayland wire message.
pub fn encode_wire_message(object_id: u32, opcode: u16, payload: &[u8]) -> Vec<u8> {
    let total_len = (8 + payload.len()) as u16;
    let size_and_op = ((total_len as u32) << 16) | (opcode as u32);
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&object_id.to_ne_bytes());
    out.extend_from_slice(&size_and_op.to_ne_bytes());
    out.extend_from_slice(payload);
    out
}

/// Encode a Wayland NUL-terminated string padded to 4-byte boundary.
pub fn encode_wl_string(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    let len_with_nul = (bytes.len() + 1) as u32;
    out.extend_from_slice(&len_with_nul.to_ne_bytes());
    out.extend_from_slice(bytes);
    out.push(0);
    while (out.len() & 3) != 0 {
        out.push(0);
    }
}

#[derive(Clone, Debug)]
pub struct WirePacket {
    pub object_id: u32,
    pub opcode: u16,
    pub payload: Vec<u8>,
}

/// Decode next complete Wayland wire packet from `buf`, returning `(packet, bytes_consumed)`.
pub fn decode_wire_message(buf: &[u8]) -> Option<(WirePacket, usize)> {
    if buf.len() < 8 {
        return None;
    }
    let object_id = u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]);
    let size_and_op = u32::from_ne_bytes([buf[4], buf[5], buf[6], buf[7]]);
    let opcode = (size_and_op & 0xffff) as u16;
    let size = ((size_and_op >> 16) & 0xffff) as usize;
    if size < 8 || buf.len() < size {
        return None;
    }
    Some((
        WirePacket {
            object_id,
            opcode,
            payload: buf[8..size].to_vec(),
        },
        size,
    ))
}

#[derive(Debug)]
pub struct WaylandClientState {
    next_id: u32,
    pub globals: HashMap<String, WaylandGlobal>,
    pub bound_objects: HashMap<&'static str, u32>,
    pub fractional_scale_120ths: u32,
    pub active_preedit: String,
    pub pending_events: Vec<InputEvent>,
    pub last_presentation_ns: u64,
    pub wide_gamut_hdr_active: bool,
}

impl Default for WaylandClientState {
    fn default() -> Self {
        Self::new()
    }
}

impl WaylandClientState {
    pub fn new() -> Self {
        Self {
            next_id: 2,
            globals: HashMap::new(),
            bound_objects: HashMap::new(),
            fractional_scale_120ths: 120,
            active_preedit: String::new(),
            pending_events: Vec::new(),
            last_presentation_ns: 0,
            wide_gamut_hdr_active: false,
        }
    }

    pub fn alloc_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    /// Build initial `wl_display.get_registry` + `wl_display.sync` wire batch.
    pub fn build_handshake(&mut self) -> (u32, u32, Vec<u8>) {
        let reg_id = self.alloc_id();
        let sync_id = self.alloc_id();
        self.bound_objects.insert("wl_registry", reg_id);
        let mut out = encode_wire_message(
            WL_DISPLAY_ID,
            WL_DISPLAY_GET_REGISTRY_OP,
            &reg_id.to_ne_bytes(),
        );
        out.extend_from_slice(&encode_wire_message(
            WL_DISPLAY_ID,
            WL_DISPLAY_SYNC_OP,
            &sync_id.to_ne_bytes(),
        ));
        (reg_id, sync_id, out)
    }

    /// Record a `wl_registry.global` announcement and return bind packet for core interfaces.
    pub fn on_registry_global(&mut self, name: u32, interface: &str, version: u32) -> Option<Vec<u8>> {
        let wanted = matches!(
            interface,
            "wl_compositor"
                | "wl_seat"
                | "wl_data_device_manager"
                | "xdg_wm_base"
                | "zxdg_decoration_manager_v1"
                | "zwp_text_input_manager_v3"
                | "wp_fractional_scale_manager_v1"
                | "wp_presentation"
                | "wp_color_manager_v1"
                | "xdg_activation_v1"
        );
        self.globals.insert(
            interface.to_string(),
            WaylandGlobal {
                name,
                interface: interface.to_string(),
                version,
            },
        );
        if !wanted {
            return None;
        }
        let reg_id = *self.bound_objects.get("wl_registry")?;
        let new_id = self.alloc_id();
        let key: &'static str = match interface {
            "wl_compositor" => "wl_compositor",
            "wl_seat" => "wl_seat",
            "wl_data_device_manager" => "wl_data_device_manager",
            "xdg_wm_base" => "xdg_wm_base",
            "zxdg_decoration_manager_v1" => "zxdg_decoration_manager_v1",
            "zwp_text_input_manager_v3" => "zwp_text_input_manager_v3",
            "wp_fractional_scale_manager_v1" => "wp_fractional_scale_manager_v1",
            "wp_presentation" => "wp_presentation",
            "wp_color_manager_v1" => "wp_color_manager_v1",
            "xdg_activation_v1" => "xdg_activation_v1",
            _ => return None,
        };
        self.bound_objects.insert(key, new_id);
        let mut payload = Vec::with_capacity(interface.len() + 20);
        payload.extend_from_slice(&name.to_ne_bytes());
        encode_wl_string(&mut payload, interface);
        payload.extend_from_slice(&version.to_ne_bytes());
        payload.extend_from_slice(&new_id.to_ne_bytes());
        Some(encode_wire_message(reg_id, WL_REGISTRY_BIND_OP, &payload))
    }

    pub fn capabilities(&self) -> WaylandCapabilities {
        WaylandCapabilities {
            compositor: self.globals.contains_key("wl_compositor"),
            xdg_shell: self.globals.contains_key("xdg_wm_base"),
            server_decorations: self.globals.contains_key("zxdg_decoration_manager_v1"),
            text_input_v3: self.globals.contains_key("zwp_text_input_manager_v3"),
            fractional_scale_v1: self.globals.contains_key("wp_fractional_scale_manager_v1"),
            presentation_time: self.globals.contains_key("wp_presentation"),
            color_management_v1: self.globals.contains_key("wp_color_manager_v1"),
            xdg_activation_v1: self.globals.contains_key("xdg_activation_v1"),
            clipboard_data_device: self.globals.contains_key("wl_data_device_manager"),
        }
    }

    /// Encode `zwp_text_input_v3.set_cursor_rectangle` + commit wire packet for CJK IME candidate positioning.
    pub fn build_ime_cursor_update(&self, ti_id: u32, rect: ImeCandidateRect) -> Vec<u8> {
        let scale = (self.fractional_scale_120ths as f32 / 120.0).max(1.0);
        let x = (rect.x / scale).round() as i32;
        let y = (rect.y / scale).round() as i32;
        let w = (rect.w / scale).round().max(1.0) as i32;
        let h = (rect.h / scale).round().max(1.0) as i32;
        let mut payload = Vec::with_capacity(16);
        payload.extend_from_slice(&x.to_ne_bytes());
        payload.extend_from_slice(&y.to_ne_bytes());
        payload.extend_from_slice(&w.to_ne_bytes());
        payload.extend_from_slice(&h.to_ne_bytes());
        let mut out = encode_wire_message(ti_id, ZWP_TEXT_INPUT_V3_SET_CURSOR_RECT_OP, &payload);
        out.extend_from_slice(&encode_wire_message(ti_id, ZWP_TEXT_INPUT_V3_COMMIT_OP, &[]));
        out
    }

    pub fn push_keyboard_event(&mut self, scancode: u32, keycode: u32, modifiers: u32, pressed: bool, timestamp_ns: u64) {
        self.pending_events.push(InputEvent {
            kind: if pressed {
                InputEventKind::KeyDown as u32
            } else {
                InputEventKind::KeyUp as u32
            },
            timestamp_ns,
            scancode,
            keycode,
            modifiers,
            ..InputEvent::default()
        });
    }

    pub fn push_ime_commit(&mut self, text: &str, timestamp_ns: u64) {
        let mut ev = InputEvent {
            kind: InputEventKind::ImeCommit as u32,
            timestamp_ns,
            ..InputEvent::default()
        };
        let bytes = text.as_bytes();
        let n = bytes.len().min(ev.utf8_inline.len());
        ev.utf8_inline[..n].copy_from_slice(&bytes[..n]);
        ev.utf8_len = n as u32;
        self.pending_events.push(ev);
    }

    pub fn on_fractional_scale(&mut self, scale_120ths: u32, w_px: f32, h_px: f32, timestamp_ns: u64) {
        self.fractional_scale_120ths = scale_120ths.max(60);
        self.pending_events.push(InputEvent {
            kind: InputEventKind::Resize as u32,
            timestamp_ns,
            delta_x: w_px,
            delta_y: h_px,
            keycode: scale_120ths,
            ..InputEvent::default()
        });
    }

    pub fn on_presentation_presented(&mut self, tv_sec: u64, tv_nsec: u32) {
        self.last_presentation_ns = tv_sec.saturating_mul(1_000_000_000) + tv_nsec as u64;
    }

    /// Resolve `$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY` socket path per Wayland specification.
    pub fn socket_path_from_env() -> Option<std::path::PathBuf> {
        let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR")?;
        let display = std::env::var_os("WAYLAND_DISPLAY").unwrap_or_else(|| "wayland-0".into());
        let candidate = std::path::Path::new(&display);
        if candidate.is_absolute() {
            Some(candidate.to_path_buf())
        } else {
            Some(std::path::Path::new(&runtime_dir).join(candidate))
        }
    }
}

#[cfg(target_os = "linux")]
pub fn connect_wayland_unix_socket() -> Result<std::os::unix::net::UnixStream, String> {
    let path = WaylandClientState::socket_path_from_env()
        .ok_or_else(|| "XDG_RUNTIME_DIR unset for Wayland connection".to_string())?;
    let stream = std::os::unix::net::UnixStream::connect(&path)
        .map_err(|e| format!("Wayland socket connect failed ({}): {e}", path.display()))?;
    // SAFETY: Valid connected file descriptor returned by `UnixStream::connect`.
    let fd = std::os::unix::io::AsRawFd::as_raw_fd(&stream);
    // SAFETY: `fcntl(F_SETFD, FD_CLOEXEC)` safely sets close-on-exec flag on valid socket fd.
    let rc = unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) };
    if rc < 0 {
        return Err("failed to mark Wayland socket FD_CLOEXEC".to_string());
    }
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wayland_handshake_registry_and_wire_codec_roundtrip() {
        let mut wl = WaylandClientState::new();
        let (reg_id, sync_id, handshake) = wl.build_handshake();
        assert_eq!(reg_id, 2);
        assert_eq!(sync_id, 3);
        let (msg1, len1) = decode_wire_message(&handshake).expect("registry msg");
        assert_eq!(msg1.object_id, WL_DISPLAY_ID);
        assert_eq!(msg1.opcode, WL_DISPLAY_GET_REGISTRY_OP);
        let (msg2, len2) = decode_wire_message(&handshake[len1..]).expect("sync msg");
        assert_eq!(msg2.opcode, WL_DISPLAY_SYNC_OP);
        assert_eq!(len1 + len2, handshake.len());

        for (i, iface) in [
            "wl_compositor",
            "xdg_wm_base",
            "zxdg_decoration_manager_v1",
            "zwp_text_input_manager_v3",
            "wp_fractional_scale_manager_v1",
            "wp_presentation",
            "wp_color_manager_v1",
            "wl_data_device_manager",
        ]
        .iter()
        .enumerate()
        {
            assert!(wl.on_registry_global(i as u32 + 1, iface, 1).is_some());
        }
        let caps = wl.capabilities();
        assert!(caps.compositor && caps.xdg_shell && caps.server_decorations);
        assert!(caps.text_input_v3 && caps.fractional_scale_v1 && caps.presentation_time);
        assert!(caps.color_management_v1 && caps.clipboard_data_device);
    }

    #[test]
    fn wayland_ime_cursor_and_input_queue_scale_cleanly() {
        let mut wl = WaylandClientState::new();
        wl.on_fractional_scale(180, 1920.0, 1080.0, 500);
        let wire = wl.build_ime_cursor_update(
            42,
            ImeCandidateRect {
                x: 150.0,
                y: 300.0,
                w: 15.0,
                h: 30.0,
                valid: 1,
                _pad: 0,
            },
        );
        let (rect_msg, len1) = decode_wire_message(&wire).unwrap();
        assert_eq!(rect_msg.object_id, 42);
        assert_eq!(rect_msg.opcode, ZWP_TEXT_INPUT_V3_SET_CURSOR_RECT_OP);
        let x = i32::from_ne_bytes(rect_msg.payload[0..4].try_into().unwrap());
        let y = i32::from_ne_bytes(rect_msg.payload[4..8].try_into().unwrap());
        assert_eq!((x, y), (100, 200));
        let (commit_msg, len2) = decode_wire_message(&wire[len1..]).unwrap();
        assert_eq!(commit_msg.opcode, ZWP_TEXT_INPUT_V3_COMMIT_OP);
        assert_eq!(len1 + len2, wire.len());

        wl.push_keyboard_event(30, b'a' as u32, 0, true, 900);
        wl.push_ime_commit("测试", 1000);
        assert_eq!(wl.pending_events.len(), 3);
    }
}
