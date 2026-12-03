//! Pure-Rust SVG decoder powered by `resvg` (`C10`).

#![forbid(unsafe_code)]

use resvg::tiny_skia;
use resvg::usvg;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedRgbaImage {
    pub width: u32,
    pub height: u32,
    /// Straight RGBA8 pixels `[r, g, b, a, ...]`.
    pub rgba: Vec<u8>,
}

/// Rasterize raw SVG bytes into straight RGBA8 pixels.
pub fn decode_svg_rgba(
    bytes: &[u8],
    width_override: Option<u32>,
    height_override: Option<u32>,
) -> Result<DecodedRgbaImage, String> {
    if bytes.is_empty() {
        return Err("empty SVG input".to_string());
    }
    let options = usvg::Options::default();
    let tree =
        usvg::Tree::from_data(bytes, &options).map_err(|e| format!("SVG parse failed: {e}"))?;
    let base_size = tree.size();
    let base_w = base_size.width().max(1.0);
    let base_h = base_size.height().max(1.0);

    let (target_w, target_h) = match (width_override, height_override) {
        (Some(w), Some(h)) if w > 0 && h > 0 => (w, h),
        (Some(w), None) if w > 0 => {
            let scaled_h = ((w as f32) * (base_h / base_w)).round().max(1.0) as u32;
            (w, scaled_h)
        }
        (None, Some(h)) if h > 0 => {
            let scaled_w = ((h as f32) * (base_w / base_h)).round().max(1.0) as u32;
            (scaled_w, h)
        }
        _ => (
            base_w.ceil().clamp(1.0, 16384.0) as u32,
            base_h.ceil().clamp(1.0, 16384.0) as u32,
        ),
    };
    if target_w == 0 || target_h == 0 || target_w > 16384 || target_h > 16384 {
        return Err(format!("invalid SVG target dimensions {target_w}x{target_h}"));
    }

    let mut pixmap = tiny_skia::Pixmap::new(target_w, target_h)
        .ok_or_else(|| format!("failed to allocate SVG pixmap {target_w}x{target_h}"))?;
    let sx = (target_w as f32) / base_w;
    let sy = (target_h as f32) / base_h;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(sx, sy),
        &mut pixmap.as_mut(),
    );

    // `tiny_skia::Pixmap` stores premultiplied RGBA; convert to straight RGBA cleanly.
    let mut rgba = pixmap.take();
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3];
        if a > 0 && a < 255 {
            let alpha = a as u16;
            px[0] = ((px[0] as u16 * 255 + alpha / 2) / alpha).min(255) as u8;
            px[1] = ((px[1] as u16 * 255 + alpha / 2) / alpha).min(255) as u8;
            px[2] = ((px[2] as u16 * 255 + alpha / 2) / alpha).min(255) as u8;
        }
    }
    Ok(DecodedRgbaImage {
        width: target_w,
        height: target_h,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_decode_and_reject_empty_or_invalid() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="4"><rect width="8" height="4" fill="red"/></svg>"#;
        let img = decode_svg_rgba(svg, None, None).expect("valid SVG");
        assert_eq!((img.width, img.height), (8, 4));
        assert_eq!(img.rgba.len(), 8 * 4 * 4);
        assert_eq!(&img.rgba[0..4], &[255, 0, 0, 255]);

        let scaled = decode_svg_rgba(svg, Some(16), None).expect("aspect scaled");
        assert_eq!((scaled.width, scaled.height), (16, 8));

        assert!(decode_svg_rgba(b"", None, None).is_err());
        assert!(decode_svg_rgba(b"<not-svg", None, None).is_err());
    }
}
