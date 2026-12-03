//! Modern terminal protocol codecs: DEC 2026, CSI u, TrueColor, Undercurl, APC, Sixel, OSC 52/8 (`C22`).

#![forbid(unsafe_code)]

use std::fmt::Write as _;

pub const DEC_SYNC_BEGIN: &[u8] = b"\x1b[?2026h";
pub const DEC_SYNC_END: &[u8] = b"\x1b[?2026l";
pub const CSI_U_PUSH: &[u8] = b"\x1b[>1u";
pub const CSI_U_POP: &[u8] = b"\x1b[<u";

pub const CAP_DEC2026: u32 = 1 << 0;
pub const CAP_CSI_U: u32 = 1 << 1;
pub const CAP_TRUECOLOR: u32 = 1 << 2;
pub const CAP_UNDERCURL: u32 = 1 << 3;
pub const CAP_SIXEL: u32 = 1 << 4;
pub const CAP_APC: u32 = 1 << 5;
pub const CAP_OSC52: u32 = 1 << 6;
pub const CAP_OSC8: u32 = 1 << 7;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TtyCapabilities(pub u32);

impl TtyCapabilities {
    pub const fn empty() -> Self {
        Self(0)
    }

    pub const fn contains(self, flag: u32) -> bool {
        (self.0 & flag) != 0
    }
}

/// Return `true` when `term_name` identifies a modern VT/ECMA-48+ emulator.
pub fn is_modern_terminal(term_name: &str) -> bool {
    let lower = term_name.to_ascii_lowercase();
    if lower.is_empty() || lower == "dumb" || lower == "vt100" || lower == "vt102" {
        return false;
    }
    lower.contains("256color")
        || lower.contains("direct")
        || lower.contains("kitty")
        || lower.contains("ghostty")
        || lower.contains("wezterm")
        || lower.contains("alacritty")
        || lower.contains("foot")
        || lower.contains("tmux")
        || lower.contains("screen")
        || lower.contains("iterm")
}

/// Detect modern terminal protocol capabilities for `term_name` + optional `COLORTERM`.
pub fn detect_capabilities(term_name: &str, colorterm: Option<&str>) -> TtyCapabilities {
    let lower = term_name.to_ascii_lowercase();
    if lower.is_empty() || lower == "dumb" || lower == "vt100" || lower == "vt102" {
        return TtyCapabilities::empty();
    }
    let truecolor_env = matches!(
        colorterm.map(|s| s.to_ascii_lowercase()).as_deref(),
        Some("truecolor" | "24bit")
    );
    if !is_modern_terminal(term_name) && !truecolor_env {
        return TtyCapabilities::empty();
    }

    let mut mask = CAP_DEC2026 | CAP_CSI_U | CAP_UNDERCURL | CAP_OSC52 | CAP_OSC8 | CAP_SIXEL;
    if truecolor_env
        || lower.contains("direct")
        || lower.contains("kitty")
        || lower.contains("ghostty")
        || lower.contains("wezterm")
        || lower.contains("alacritty")
        || lower.contains("foot")
        || lower.contains("iterm")
    {
        mask |= CAP_TRUECOLOR;
    }
    if lower.contains("kitty")
        || lower.contains("ghostty")
        || lower.contains("wezterm")
        || lower.contains("256color")
        || lower.contains("direct")
    {
        mask |= CAP_APC;
    }
    TtyCapabilities(mask)
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UnderlineStyle {
    #[default]
    None = 0,
    Single = 1,
    Double = 2,
    Curly = 3,
    Dotted = 4,
    Dashed = 5,
}

pub fn write_sgr_reset(out: &mut Vec<u8>) {
    out.extend_from_slice(b"\x1b[0m");
}

pub fn write_sgr_fg_rgb(out: &mut Vec<u8>, rgb: [u8; 3]) {
    let _ = write!(
        &mut StringWrapper(out),
        "\x1b[38;2;{};{};{}m",
        rgb[0],
        rgb[1],
        rgb[2]
    );
}

pub fn write_sgr_bg_rgb(out: &mut Vec<u8>, rgb: [u8; 3]) {
    let _ = write!(
        &mut StringWrapper(out),
        "\x1b[48;2;{};{};{}m",
        rgb[0],
        rgb[1],
        rgb[2]
    );
}

pub fn write_sgr_underline_style(out: &mut Vec<u8>, style: UnderlineStyle) {
    let code = style as u8;
    if code == 0 {
        out.extend_from_slice(b"\x1b[24m");
    } else {
        let _ = write!(&mut StringWrapper(out), "\x1b[4:{code}m");
    }
}

pub fn write_sgr_underline_color_rgb(out: &mut Vec<u8>, rgb: [u8; 3]) {
    let _ = write!(
        &mut StringWrapper(out),
        "\x1b[58:2::{}:{}:{}m",
        rgb[0],
        rgb[1],
        rgb[2]
    );
}

struct StringWrapper<'a>(&'a mut Vec<u8>);

impl core::fmt::Write for StringWrapper<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.0.extend_from_slice(s.as_bytes());
        Ok(())
    }
}

/// Decoded CSI u progressive keyboard event (`\x1b[<cp>[:<shifted>[:<base>]][;<mods>[:<type>]]u`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CsiUKey {
    pub codepoint: u32,
    pub modifiers: u32,
    pub event_type: u8,
    pub consumed: usize,
}

pub fn decode_csi_u(bytes: &[u8]) -> Option<CsiUKey> {
    if bytes.len() < 4 || bytes[0] != 0x1b || bytes[1] != b'[' {
        return None;
    }
    let mut end = None;
    for (idx, &b) in bytes.iter().enumerate().skip(2).take(62) {
        if b == b'u' {
            end = Some(idx);
            break;
        }
        if !(b.is_ascii_digit() || b == b';' || b == b':') {
            return None;
        }
    }
    let end_idx = end?;
    let body = core::str::from_utf8(&bytes[2..end_idx]).ok()?;
    if body.is_empty() {
        return None;
    }

    let mut sections = body.split(';');
    let key_part = sections.next()?;
    let mod_part = sections.next();
    if sections.next().is_some() {
        return None;
    }

    let cp_str = key_part.split(':').next()?;
    let codepoint = cp_str.parse::<u32>().ok()?;
    if codepoint == 0 {
        return None;
    }

    let (modifiers, event_type) = if let Some(mp) = mod_part {
        let mut sub = mp.split(':');
        let m_str = sub.next()?;
        let m_raw = if m_str.is_empty() {
            1u32
        } else {
            m_str.parse::<u32>().ok()?
        };
        let et_raw = match sub.next() {
            Some(s) if !s.is_empty() => s.parse::<u8>().ok()?,
            _ => 1u8,
        };
        if sub.next().is_some() {
            return None;
        }
        (m_raw.saturating_sub(1), et_raw)
    } else {
        (0u32, 1u8)
    };

    Some(CsiUKey {
        codepoint,
        modifiers,
        event_type,
        consumed: end_idx + 1,
    })
}

const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn encode_base64(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0];
        let b1 = if chunk.len() > 1 { chunk[1] } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] } else { 0 };
        let triple = ((b0 as u32) << 16) | ((b1 as u32) << 8) | (b2 as u32);
        out.push(B64_TABLE[((triple >> 18) & 0x3f) as usize]);
        out.push(B64_TABLE[((triple >> 12) & 0x3f) as usize]);
        out.push(if chunk.len() > 1 {
            B64_TABLE[((triple >> 6) & 0x3f) as usize]
        } else {
            b'='
        });
        out.push(if chunk.len() > 2 {
            B64_TABLE[(triple & 0x3f) as usize]
        } else {
            b'='
        });
    }
    out
}

/// Encode an OSC 52 clipboard write (`\x1b]52;<sel>;<base64>\x1b\\`).
pub fn encode_osc52_set(selection: u8, utf8: &[u8]) -> Vec<u8> {
    let sel = if matches!(selection, b'c' | b'p' | b's' | b'0'..=b'7') {
        selection
    } else {
        b'c'
    };
    let b64 = encode_base64(utf8);
    let mut out = Vec::with_capacity(b64.len() + 12);
    out.extend_from_slice(b"\x1b]52;");
    out.push(sel);
    out.push(b';');
    out.extend_from_slice(&b64);
    out.extend_from_slice(b"\x1b\\");
    out
}

/// Encode an OSC 8 explicit hyperlink (`\x1b]8;<params>;<url>\x1b\\<text>\x1b]8;;\x1b\\`).
pub fn encode_osc8_hyperlink(url: &str, text: &str, id: Option<&str>) -> Vec<u8> {
    let mut out = Vec::with_capacity(url.len() + text.len() + 32);
    out.extend_from_slice(b"\x1b]8;");
    if let Some(link_id) = id {
        if !link_id.is_empty() {
            out.extend_from_slice(b"id=");
            out.extend_from_slice(link_id.as_bytes());
        }
    }
    out.push(b';');
    out.extend_from_slice(url.as_bytes());
    out.extend_from_slice(b"\x1b\\");
    out.extend_from_slice(text.as_bytes());
    out.extend_from_slice(b"\x1b]8;;\x1b\\");
    out
}

/// Encode Kitty APC graphics chunks (`\x1b_G...;\x1b\\`) from raw 32-bit RGBA pixels.
pub fn encode_apc_rgba(rgba: &[u8], width: u32, height: u32, image_id: u32) -> Vec<u8> {
    let expected = (width as usize).saturating_mul(height as usize).saturating_mul(4);
    if width == 0 || height == 0 || rgba.len() < expected {
        return Vec::new();
    }
    let b64 = encode_base64(&rgba[..expected]);
    const CHUNK_SIZE: usize = 4096;
    let total_chunks = b64.len().max(1).div_ceil(CHUNK_SIZE);
    let mut out = Vec::with_capacity(b64.len() + total_chunks * 36);
    for (idx, chunk) in b64.chunks(CHUNK_SIZE).enumerate() {
        let more = u8::from(idx + 1 < total_chunks);
        out.extend_from_slice(b"\x1b_G");
        if idx == 0 {
            let _ = write!(
                &mut StringWrapper(&mut out),
                "a=T,f=32,s={width},v={height},i={image_id},m={more};"
            );
        } else {
            let _ = write!(&mut StringWrapper(&mut out), "m={more};");
        }
        out.extend_from_slice(chunk);
        out.extend_from_slice(b"\x1b\\");
    }
    out
}

/// Encode a DCS Sixel image (`\x1bPq...\x1b\\`) from raw 32-bit RGBA pixels.
pub fn encode_sixel_rgba(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
    let expected = (width as usize).saturating_mul(height as usize).saturating_mul(4);
    if width == 0 || height == 0 || rgba.len() < expected {
        return Vec::new();
    }
    let w = width as usize;
    let h = height as usize;
    // Quantize to a compact 64-color RGB cube (`2 bits/channel` -> 0..=63).
    let mut palette_used = [false; 64];
    let mut indexed = vec![0u8; w * h];
    for i in 0..(w * h) {
        let px = &rgba[i * 4..i * 4 + 4];
        if px[3] < 128 {
            indexed[i] = 255; // transparent
            continue;
        }
        let r = (px[0] >> 6) as u8;
        let g = (px[1] >> 6) as u8;
        let b = (px[2] >> 6) as u8;
        let c = (r << 4) | (g << 2) | b;
        palette_used[c as usize] = true;
        indexed[i] = c;
    }

    let mut out = Vec::with_capacity(w * h + 256);
    let _ = write!(&mut StringWrapper(&mut out), "\x1bPq\"1;1;{w};{h}");
    for (idx, &used) in palette_used.iter().enumerate() {
        if !used {
            continue;
        }
        let r_pct = ((idx >> 4) & 3) * 100 / 3;
        let g_pct = ((idx >> 2) & 3) * 100 / 3;
        let b_pct = (idx & 3) * 100 / 3;
        let _ = write!(&mut StringWrapper(&mut out), "#{idx};2;{r_pct};{g_pct};{b_pct}");
    }

    for band_y in (0..h).step_by(6) {
        let mut first_color_in_band = true;
        for (color_idx, &used) in palette_used.iter().enumerate() {
            if !used {
                continue;
            }
            let mut row_bytes = Vec::with_capacity(w);
            let mut any_pixel = false;
            for x in 0..w {
                let mut bits = 0u8;
                for dy in 0..6 {
                    let y = band_y + dy;
                    if y < h && indexed[y * w + x] as usize == color_idx {
                        bits |= 1 << dy;
                    }
                }
                if bits != 0 {
                    any_pixel = true;
                }
                row_bytes.push(63 + bits);
            }
            if !any_pixel {
                continue;
            }
            if !first_color_in_band {
                out.push(b'$');
            }
            first_color_in_band = false;
            let _ = write!(&mut StringWrapper(&mut out), "#{color_idx}");
            // RLE encode `row_bytes`.
            let mut pos = 0usize;
            while pos < row_bytes.len() {
                let ch = row_bytes[pos];
                let mut run = 1usize;
                while pos + run < row_bytes.len() && row_bytes[pos + run] == ch {
                    run += 1;
                }
                if run >= 4 {
                    let _ = write!(&mut StringWrapper(&mut out), "!{run}{}", ch as char);
                } else {
                    for _ in 0..run {
                        out.push(ch);
                    }
                }
                pos += run;
            }
        }
        if band_y + 6 < h {
            out.push(b'-');
        }
    }

    out.extend_from_slice(b"\x1b\\");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_detection_matches_modern_vs_legacy_terminals() {
        let dumb = detect_capabilities("dumb", None);
        assert_eq!(dumb, TtyCapabilities::empty());

        let vt100 = detect_capabilities("vt100", Some("truecolor"));
        assert_eq!(vt100, TtyCapabilities::empty());

        let xterm_tc = detect_capabilities("xterm-256color", Some("truecolor"));
        assert!(xterm_tc.contains(CAP_DEC2026));
        assert!(xterm_tc.contains(CAP_CSI_U));
        assert!(xterm_tc.contains(CAP_TRUECOLOR));
        assert!(xterm_tc.contains(CAP_UNDERCURL));
        assert!(xterm_tc.contains(CAP_OSC52));
        assert!(xterm_tc.contains(CAP_OSC8));
        assert!(xterm_tc.contains(CAP_SIXEL));
        assert!(xterm_tc.contains(CAP_APC));
    }

    #[test]
    fn csi_u_decodes_modifiers_and_functional_keys() {
        assert_eq!(decode_csi_u(b""), None);
        assert_eq!(decode_csi_u(b"\x1b[u"), None);
        assert_eq!(
            decode_csi_u(b"\x1b[105;5u"),
            Some(CsiUKey {
                codepoint: 105,
                modifiers: 4,
                event_type: 1,
                consumed: 8,
            })
        );
        assert_eq!(
            decode_csi_u(b"\x1b[13;2u"),
            Some(CsiUKey {
                codepoint: 13,
                modifiers: 1,
                event_type: 1,
                consumed: 7,
            })
        );
        assert_eq!(
            decode_csi_u(b"\x1b[59;5:1u"),
            Some(CsiUKey {
                codepoint: 59,
                modifiers: 4,
                event_type: 1,
                consumed: 9,
            })
        );
        assert_eq!(decode_csi_u(b"\x1b[0;5u"), None);
    }

    #[test]
    fn osc52_osc8_apc_and_sixel_roundtrip_wire_framing() {
        assert_eq!(encode_base64(b"hi"), b"aGk=");
        let osc52 = encode_osc52_set(b'c', b"femacs");
        assert!(osc52.starts_with(b"\x1b]52;c;"));
        assert!(osc52.ends_with(b"\x1b\\"));
        assert!(osc52.windows(8).any(|w| w == b"ZmVtYWNz"));

        let osc8 = encode_osc8_hyperlink("https://example.org", "Open", Some("1"));
        assert!(osc8.starts_with(b"\x1b]8;id=1;https://example.org\x1b\\Open"));
        assert!(osc8.ends_with(b"\x1b]8;;\x1b\\"));

        let apc = encode_apc_rgba(b"1234", 1, 1, 7);
        let apc_s = core::str::from_utf8(&apc).unwrap();
        assert!(apc_s.starts_with("\x1b_Ga=T,f=32,s=1,v=1,i=7,m=0;"));
        assert!(apc_s.ends_with("\x1b\\"));

        let rgba = [255u8, 0, 0, 255, 0, 255, 0, 255];
        let sixel = encode_sixel_rgba(&rgba, 2, 1);
        assert!(sixel.starts_with(b"\x1bPq\"1;1;2;1"));
        assert!(sixel.ends_with(b"\x1b\\"));
        assert!(encode_sixel_rgba(&[], 0, 0).is_empty());
    }
}
