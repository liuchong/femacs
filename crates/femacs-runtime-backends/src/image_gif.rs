//! Pure-Rust GIF decoder powered by `gif` (`C10`).

#![forbid(unsafe_code)]

use std::io::Cursor;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedGifFrame {
    pub width: u16,
    pub height: u16,
    /// Frame delay in milliseconds (10ms ticks * 10).
    pub delay_ms: u32,
    /// Full composited canvas RGBA8 bytes.
    pub rgba: Vec<u8>,
}

/// Decode all frames of a GIF stream onto full composited RGBA8 canvases.
pub fn decode_gif_frames_rgba(bytes: &[u8]) -> Result<Vec<DecodedGifFrame>, String> {
    if bytes.len() < 6 || (!bytes.starts_with(b"GIF87a") && !bytes.starts_with(b"GIF89a")) {
        return Err("invalid GIF header".to_string());
    }
    let mut opts = gif::DecodeOptions::new();
    opts.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = opts
        .read_info(Cursor::new(bytes))
        .map_err(|e| format!("GIF header decode failed: {e}"))?;

    let canvas_w = decoder.width();
    let canvas_h = decoder.height();
    if canvas_w == 0 || canvas_h == 0 {
        return Err("GIF has zero canvas dimensions".to_string());
    }
    let canvas_len = (canvas_w as usize)
        .checked_mul(canvas_h as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "GIF canvas size overflow".to_string())?;
    let mut canvas = vec![0u8; canvas_len];
    let mut frames_out = Vec::new();

    while let Some(frame) = decoder
        .read_next_frame()
        .map_err(|e| format!("GIF frame decode failed: {e}"))?
    {
        let prev_canvas = match frame.dispose {
            gif::DisposalMethod::Previous => Some(canvas.clone()),
            _ => None,
        };
        let fw = frame.width as usize;
        let fh = frame.height as usize;
        let fx = frame.left as usize;
        let fy = frame.top as usize;
        let cw = canvas_w as usize;
        let ch = canvas_h as usize;

        for row in 0..fh {
            let cy = fy + row;
            if cy >= ch {
                break;
            }
            for col in 0..fw {
                let cx = fx + col;
                if cx >= cw {
                    break;
                }
                let src_idx = (row * fw + col) * 4;
                if src_idx + 4 > frame.buffer.len() {
                    break;
                }
                let a = frame.buffer[src_idx + 3];
                if a != 0 {
                    let dst_idx = (cy * cw + cx) * 4;
                    canvas[dst_idx..dst_idx + 4].copy_from_slice(&frame.buffer[src_idx..src_idx + 4]);
                }
            }
        }

        frames_out.push(DecodedGifFrame {
            width: canvas_w,
            height: canvas_h,
            delay_ms: (frame.delay as u32).saturating_mul(10),
            rgba: canvas.clone(),
        });

        match frame.dispose {
            gif::DisposalMethod::Background => {
                for row in 0..fh {
                    let cy = fy + row;
                    if cy >= ch {
                        break;
                    }
                    for col in 0..fw {
                        let cx = fx + col;
                        if cx >= cw {
                            break;
                        }
                        let dst_idx = (cy * cw + cx) * 4;
                        canvas[dst_idx..dst_idx + 4].fill(0);
                    }
                }
            }
            gif::DisposalMethod::Previous => {
                if let Some(prev) = prev_canvas {
                    canvas = prev;
                }
            }
            gif::DisposalMethod::Any | gif::DisposalMethod::Keep => {}
        }
    }

    if frames_out.is_empty() {
        return Err("GIF contains no image frames".to_string());
    }
    Ok(frames_out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gif_decode_1x1_and_reject_corrupt() {
        // Minimal valid 1x1 GIF89a (red pixel, 100ms delay).
        let gif_bytes: &[u8] = &[
            b'G', b'I', b'F', b'8', b'9', b'a',
            0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00,
            0xff, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x21, 0xf9, 0x04, 0x00, 0x0a, 0x00, 0x00, 0x00,
            0x2c, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00,
            0x02, 0x02, 0x44, 0x01, 0x00,
            0x3b,
        ];
        let frames = decode_gif_frames_rgba(gif_bytes).expect("1x1 GIF");
        assert_eq!(frames.len(), 1);
        assert_eq!((frames[0].width, frames[0].height, frames[0].delay_ms), (1, 1, 100));
        assert_eq!(frames[0].rgba, vec![255, 0, 0, 255]);

        assert!(decode_gif_frames_rgba(b"PNG").is_err());
        assert!(decode_gif_frames_rgba(b"GIF89a").is_err());
    }
}
