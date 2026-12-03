//! Pure-Rust WebP & animated WebP decoder backed by `image-webp` (`C10`).
//!
//! Exports all 12 `WebP*` symbols required by `crates/lisp-vm/src/ported/src/image.rs`
//! with zero `libwebp`/`libwebpdemux`/`libsharpyuv` dylib linkage.

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]
#![allow(non_camel_case_types, non_snake_case)]

use core::ffi::{c_int, c_uint, c_void};
use std::io::Cursor;
use image_webp::WebPDecoder;

pub const VP8_STATUS_OK: c_int = 0;
pub const VP8_STATUS_BITSTREAM_ERROR: c_int = 3;
pub const WEBP_FF_FORMAT_FLAGS: c_uint = 0;
pub const ALPHA_FLAG: c_uint = 1 << 4;
pub const ANIMATION_FLAG: c_uint = 1 << 1;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WebPBitstreamFeatures {
    pub width: c_int,
    pub height: c_int,
    pub has_alpha: c_int,
    pub has_animation: c_int,
    pub format: c_int,
    pub pad: [c_uint; 5],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WebPData {
    pub bytes: *const u8,
    pub size: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WebPAnimInfo {
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub loop_count: u32,
    pub bgcolor: u32,
    pub frame_count: u32,
    pub pad: [u32; 4],
}

pub struct WebPAnimDecoder {
    bytes: Vec<u8>,
    frames: Vec<(Vec<u8>, u32)>,
    width: u32,
    height: u32,
    has_alpha: bool,
    loop_count: u32,
    next_idx: usize,
    cumulative_ts_ms: u32,
    current_rgba: Vec<u8>,
}

impl WebPAnimDecoder {
    fn from_bytes(bytes: Vec<u8>) -> Result<Self, String> {
        let mut dec = WebPDecoder::new(Cursor::new(&bytes))
            .map_err(|e| format!("WebP anim init failed: {e}"))?;
        let (width, height) = dec.dimensions();
        let has_alpha = dec.has_alpha();
        let loop_count = match dec.loop_count() {
            image_webp::LoopCount::Forever => 0,
            image_webp::LoopCount::Times(n) => n.get() as u32,
        };
        let frame_size = dec
            .output_buffer_size()
            .ok_or_else(|| "WebP frame size overflow".to_string())?;
        let mut frames = Vec::new();
        if dec.is_animated() {
            loop {
                let mut raw = vec![0u8; frame_size];
                match dec.read_frame(&mut raw) {
                    Ok(dur_ms) => {
                        let rgba = if has_alpha {
                            raw
                        } else {
                            let mut expanded = Vec::with_capacity((width as usize) * (height as usize) * 4);
                            for px in raw.chunks_exact(3) {
                                expanded.extend_from_slice(&[px[0], px[1], px[2], 255]);
                            }
                            expanded
                        };
                        frames.push((rgba, dur_ms));
                    }
                    Err(image_webp::DecodingError::NoMoreFrames) => break,
                    Err(e) => return Err(format!("WebP anim frame failed: {e}")),
                }
            }
        } else {
            let mut raw = vec![0u8; frame_size];
            dec.read_image(&mut raw)
                .map_err(|e| format!("WebP still decode failed: {e}"))?;
            let rgba = if has_alpha {
                raw
            } else {
                let mut expanded = Vec::with_capacity((width as usize) * (height as usize) * 4);
                for px in raw.chunks_exact(3) {
                    expanded.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
                expanded
            };
            frames.push((rgba, 0));
        }
        if frames.is_empty() {
            return Err("WebP animation has zero frames".to_string());
        }
        Ok(Self {
            bytes,
            frames,
            width,
            height,
            has_alpha,
            loop_count,
            next_idx: 0,
            cumulative_ts_ms: 0,
            current_rgba: Vec::new(),
        })
    }
}

fn decode_still_webp(data: &[u8], want_alpha: bool) -> Result<(u32, u32, Vec<u8>), String> {
    let mut dec = WebPDecoder::new(Cursor::new(data))
        .map_err(|e| format!("WebP header failed: {e}"))?;
    let (w, h) = dec.dimensions();
    let src_has_alpha = dec.has_alpha();
    let buf_len = dec
        .output_buffer_size()
        .ok_or_else(|| "WebP output size overflow".to_string())?;
    let mut raw = vec![0u8; buf_len];
    dec.read_image(&mut raw)
        .map_err(|e| format!("WebP decode failed: {e}"))?;
    let pixels = (w as usize).saturating_mul(h as usize);
    let out = match (src_has_alpha, want_alpha) {
        (true, true) | (false, false) => raw,
        (false, true) => {
            let mut rgba = Vec::with_capacity(pixels * 4);
            for px in raw.chunks_exact(3) {
                rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            rgba
        }
        (true, false) => {
            let mut rgb = Vec::with_capacity(pixels * 3);
            for px in raw.chunks_exact(4) {
                rgb.extend_from_slice(&px[..3]);
            }
            rgb
        }
    };
    Ok((w, h, out))
}

unsafe fn alloc_copy_c(src: &[u8]) -> *mut u8 {
    let len = src.len().max(1);
    // SAFETY: `libc::malloc` paired cleanly with `WebPFree` (`libc::free`).
    let ptr = unsafe { libc::malloc(len) }.cast::<u8>();
    if ptr.is_null() {
        return core::ptr::null_mut();
    }
    if !src.is_empty() {
        // SAFETY: `ptr` owns `src.len()` freshly allocated writable bytes.
        unsafe { core::ptr::copy_nonoverlapping(src.as_ptr(), ptr, src.len()) };
    }
    ptr
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn WebPGetFeaturesInternal(
    data: *const u8,
    data_size: usize,
    features: *mut WebPBitstreamFeatures,
    _version: c_int,
) -> c_int {
    if data.is_null() || data_size == 0 || features.is_null() {
        return VP8_STATUS_BITSTREAM_ERROR;
    }
    // SAFETY: Caller supplies readable slice `data[..data_size]`.
    let bytes = unsafe { core::slice::from_raw_parts(data, data_size) };
    let Ok(dec) = WebPDecoder::new(Cursor::new(bytes)) else {
        return VP8_STATUS_BITSTREAM_ERROR;
    };
    let (w, h) = dec.dimensions();
    // SAFETY: Non-null caller-owned `WebPBitstreamFeatures`.
    unsafe {
        *features = WebPBitstreamFeatures {
            width: w as c_int,
            height: h as c_int,
            has_alpha: c_int::from(dec.has_alpha()),
            has_animation: c_int::from(dec.is_animated()),
            format: 0,
            pad: [0; 5],
        };
    }
    VP8_STATUS_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn WebPDecodeRGBA(
    data: *const u8,
    data_size: usize,
    width: *mut c_int,
    height: *mut c_int,
) -> *mut u8 {
    if data.is_null() || data_size == 0 {
        return core::ptr::null_mut();
    }
    // SAFETY: Caller supplies readable `data[..data_size]`.
    let bytes = unsafe { core::slice::from_raw_parts(data, data_size) };
    let Ok((w, h, out)) = decode_still_webp(bytes, true) else {
        return core::ptr::null_mut();
    };
    // SAFETY: Writes optional dimensions and transfers `malloc` buffer to `WebPFree`.
    unsafe {
        if !width.is_null() {
            *width = w as c_int;
        }
        if !height.is_null() {
            *height = h as c_int;
        }
        alloc_copy_c(&out)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn WebPDecodeRGB(
    data: *const u8,
    data_size: usize,
    width: *mut c_int,
    height: *mut c_int,
) -> *mut u8 {
    if data.is_null() || data_size == 0 {
        return core::ptr::null_mut();
    }
    // SAFETY: Caller supplies readable `data[..data_size]`.
    let bytes = unsafe { core::slice::from_raw_parts(data, data_size) };
    let Ok((w, h, out)) = decode_still_webp(bytes, false) else {
        return core::ptr::null_mut();
    };
    // SAFETY: Writes optional dimensions and transfers `malloc` buffer to `WebPFree`.
    unsafe {
        if !width.is_null() {
            *width = w as c_int;
        }
        if !height.is_null() {
            *height = h as c_int;
        }
        alloc_copy_c(&out)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn WebPFree(ptr: *mut c_void) {
    if !ptr.is_null() {
        // SAFETY: Matches `alloc_copy_c`'s `libc::malloc`.
        unsafe { libc::free(ptr) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn WebPAnimDecoderNewInternal(
    webp_data: *const WebPData,
    _dec_options: *const c_void,
    _version: c_int,
) -> *mut WebPAnimDecoder {
    if webp_data.is_null() {
        return core::ptr::null_mut();
    }
    // SAFETY: Caller provides readable `WebPData`.
    let (ptr, size) = unsafe { ((*webp_data).bytes, (*webp_data).size) };
    if ptr.is_null() || size == 0 {
        return core::ptr::null_mut();
    }
    // SAFETY: Valid slice `ptr[..size]` owned by animation cache or caller.
    let bytes = unsafe { core::slice::from_raw_parts(ptr, size) }.to_vec();
    match WebPAnimDecoder::from_bytes(bytes) {
        Ok(dec) => Box::into_raw(Box::new(dec)),
        Err(_) => core::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn WebPAnimDecoderGetInfo(
    dec: *const WebPAnimDecoder,
    info: *mut WebPAnimInfo,
) -> c_int {
    if dec.is_null() || info.is_null() {
        return 0;
    }
    // SAFETY: Valid `WebPAnimDecoder` handle and writable `WebPAnimInfo`.
    unsafe {
        let d = &*dec;
        *info = WebPAnimInfo {
            canvas_width: d.width,
            canvas_height: d.height,
            loop_count: d.loop_count,
            bgcolor: 0,
            frame_count: d.frames.len() as u32,
            pad: [0; 4],
        };
    }
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn WebPAnimDecoderGetDemuxer(dec: *const WebPAnimDecoder) -> *const c_void {
    dec.cast::<c_void>()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn WebPDemuxGetI(dmux: *const c_void, feature: c_uint) -> u32 {
    if dmux.is_null() {
        return 0;
    }
    if feature == WEBP_FF_FORMAT_FLAGS {
        // SAFETY: `WebPAnimDecoderGetDemuxer` returned `dec` cast to `*const c_void`.
        let d = unsafe { &*(dmux.cast::<WebPAnimDecoder>()) };
        let mut flags = 0u32;
        if d.has_alpha {
            flags |= ALPHA_FLAG;
        }
        if d.frames.len() > 1 || !d.bytes.is_empty() {
            flags |= ANIMATION_FLAG;
        }
        return flags;
    }
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn WebPAnimDecoderHasMoreFrames(dec: *const WebPAnimDecoder) -> c_int {
    if dec.is_null() {
        return 0;
    }
    // SAFETY: Valid `WebPAnimDecoder`.
    let d = unsafe { &*dec };
    c_int::from(d.next_idx < d.frames.len())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn WebPAnimDecoderGetNext(
    dec: *mut WebPAnimDecoder,
    buf: *mut *mut u8,
    timestamp: *mut c_int,
) -> c_int {
    if dec.is_null() || buf.is_null() || timestamp.is_null() {
        return 0;
    }
    // SAFETY: Valid `WebPAnimDecoder` and writable `buf`/`timestamp` outputs.
    unsafe {
        let d = &mut *dec;
        if d.next_idx >= d.frames.len() {
            return 0;
        }
        let (ref frame_rgba, dur_ms) = d.frames[d.next_idx];
        d.current_rgba.clear();
        d.current_rgba.extend_from_slice(frame_rgba);
        d.cumulative_ts_ms = d.cumulative_ts_ms.saturating_add(dur_ms);
        d.next_idx += 1;
        *buf = d.current_rgba.as_mut_ptr();
        *timestamp = d.cumulative_ts_ms as c_int;
    }
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn WebPAnimDecoderReset(dec: *mut WebPAnimDecoder) {
    if !dec.is_null() {
        // SAFETY: Valid `WebPAnimDecoder`.
        unsafe {
            (*dec).next_idx = 0;
            (*dec).cumulative_ts_ms = 0;
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn WebPAnimDecoderDelete(dec: *mut WebPAnimDecoder) {
    if !dec.is_null() {
        // SAFETY: `dec` was created by `WebPAnimDecoderNewInternal` and freed once here.
        unsafe { drop(Box::from_raw(dec)) };
    }
}

pub fn anchor() {
    let _ = (
        WebPGetFeaturesInternal as *const (),
        WebPDecodeRGBA as *const (),
        WebPDecodeRGB as *const (),
        WebPFree as *const (),
        WebPAnimDecoderNewInternal as *const (),
        WebPAnimDecoderGetInfo as *const (),
        WebPAnimDecoderGetDemuxer as *const (),
        WebPDemuxGetI as *const (),
        WebPAnimDecoderHasMoreFrames as *const (),
        WebPAnimDecoderGetNext as *const (),
        WebPAnimDecoderReset as *const (),
        WebPAnimDecoderDelete as *const (),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webp_rejects_empty_and_invalid_streams() {
        assert!(decode_still_webp(b"", true).is_err());
        assert!(decode_still_webp(b"NOT_WEBP_RIFF", true).is_err());
        // SAFETY: Valid non-null input slice passed to C-ABI entrypoint.
        unsafe {
            assert!(WebPDecodeRGBA(b"BAD!".as_ptr(), 4, core::ptr::null_mut(), core::ptr::null_mut()).is_null());
        }
    }
}
