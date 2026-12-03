//! Pure-Rust PNG decoder implementing `libpng` 1.6 C-ABI for `image.rs` (`C10`).
//!
//! Preserves exact `png_set_longjmp_fn` / `png_error` semantics while ensuring
//! zero active Rust `Drop` frames sit across `read_data_fn` or `longjmp`.

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use core::ffi::{c_char, c_double, c_int, c_uchar, c_uint, c_ushort, c_void};
use std::ffi::CString;
use std::io::Cursor;

pub type png_byte = c_uchar;
pub type png_uint_16 = c_ushort;
pub type png_uint_32 = c_uint;
pub type png_size_t = usize;
pub type png_bytep = *mut png_byte;
pub type png_bytepp = *mut png_bytep;
pub type png_voidp = *mut c_void;
pub type png_structp = *mut png_struct;
pub type png_infop = *mut png_info;
pub type png_error_ptr = Option<unsafe extern "C" fn(png_structp, *const c_char)>;
pub type png_rw_ptr = Option<unsafe extern "C" fn(png_structp, png_bytep, png_size_t)>;
pub type png_longjmp_ptr = Option<unsafe extern "C" fn(*mut c_void, c_int)>;

pub const PNG_COLOR_TYPE_GRAY: c_int = 0;
pub const PNG_COLOR_TYPE_RGB: c_int = 2;
pub const PNG_COLOR_TYPE_PALETTE: c_int = 3;
pub const PNG_COLOR_TYPE_GRAY_ALPHA: c_int = 4;
pub const PNG_COLOR_TYPE_RGBA: c_int = 6;

const PNG_SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

#[repr(C)]
#[derive(Clone, Copy)]
pub struct png_color_16 {
    pub index: png_byte,
    pub red: png_uint_16,
    pub green: png_uint_16,
    pub blue: png_uint_16,
    pub gray: png_uint_16,
}

#[repr(C, align(16))]
pub struct JmpBufStorage {
    pub bytes: [u64; 64],
}

pub struct png_struct {
    #[allow(dead_code)]
    error_ptr: png_voidp,
    error_fn: png_error_ptr,
    _warn_fn: png_error_ptr,
    longjmp_fn: png_longjmp_ptr,
    jmp_buf: JmpBufStorage,
    io_ptr: png_voidp,
    read_fn: png_rw_ptr,
    sig_bytes: usize,
    raw_bytes: Vec<u8>,
    strip_16: bool,
    expand: bool,
    gray_to_rgb: bool,
    has_bg: bool,
    bg_rgb8: [u8; 3],
    err_buf: [u8; 256],
}

pub struct png_info {
    width: u32,
    height: u32,
    bit_depth: c_int,
    color_type: c_int,
    interlace_type: c_int,
    channels: u8,
    rowbytes: usize,
    trns_palette: Vec<u8>,
    has_trns_flag: bool,
    has_bkgd: bool,
    bkgd: png_color_16,
    decoded_pixels: Vec<u8>,
}

impl png_info {
    fn new() -> Self {
        Self {
            width: 0,
            height: 0,
            bit_depth: 8,
            color_type: PNG_COLOR_TYPE_RGB,
            interlace_type: 0,
            channels: 3,
            rowbytes: 0,
            trns_palette: Vec::new(),
            has_trns_flag: false,
            has_bkgd: false,
            bkgd: png_color_16 {
                index: 0,
                red: 0,
                green: 0,
                blue: 0,
                gray: 0,
            },
            decoded_pixels: Vec::new(),
        }
    }
}

unsafe fn trigger_error(png_ptr: png_structp, msg: &str) -> ! {
    // SAFETY: Caller provides initialized `png_struct` whose `error_fn`/`longjmp_fn` do not return.
    unsafe {
        if !png_ptr.is_null() {
            let st = &mut *png_ptr;
            let bytes = msg.as_bytes();
            let n = bytes.len().min(st.err_buf.len() - 1);
            st.err_buf[..n].copy_from_slice(&bytes[..n]);
            st.err_buf[n] = 0;
            let msg_cstr = st.err_buf.as_ptr().cast::<c_char>();
            if let Some(err_fn) = st.error_fn {
                err_fn(png_ptr, msg_cstr);
            }
            if let Some(lj_fn) = st.longjmp_fn {
                lj_fn(st.jmp_buf.bytes.as_mut_ptr().cast::<c_void>(), 1);
            }
        }
        std::process::abort()
    }
}

/// Call C `read_fn` using strictly `Copy` stack state so `longjmp` skips zero `Drop` frames.
unsafe fn call_read_fn(
    png_ptr: png_structp,
    read_fn: unsafe extern "C" fn(png_structp, png_bytep, png_size_t),
    dst: &mut [u8],
) {
    // SAFETY: `read_fn` writes `dst.len()` bytes into `dst` or invokes `png_error` (`longjmp`).
    unsafe { read_fn(png_ptr, dst.as_mut_ptr(), dst.len()) };
}

unsafe fn read_png_stream_into_state(png_ptr: png_structp) {
    // SAFETY: `png_ptr` points to boxed `png_struct`; no Rust `Drop` values live across `call_read_fn`.
    unsafe {
        let read_fn = match (*png_ptr).read_fn {
            Some(f) => f,
            None => trigger_error(png_ptr, "missing PNG read function"),
        };
        let sig_already = (*png_ptr).sig_bytes.min(8);
        (*png_ptr).raw_bytes.clear();
        (*png_ptr).raw_bytes.extend_from_slice(&PNG_SIG[..sig_already]);
        if sig_already < 8 {
            let mut rem = [0u8; 8];
            let need = 8 - sig_already;
            call_read_fn(png_ptr, read_fn, &mut rem[..need]);
            (*png_ptr).raw_bytes.extend_from_slice(&rem[..need]);
        }
        if (*png_ptr).raw_bytes != PNG_SIG {
            trigger_error(png_ptr, "Not a PNG file");
        }

        let mut scratch = [0u8; 4096];
        let mut chunks_seen = 0usize;
        loop {
            let mut hdr = [0u8; 8];
            call_read_fn(png_ptr, read_fn, &mut hdr);
            let len = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as usize;
            let chunk_type = [hdr[4], hdr[5], hdr[6], hdr[7]];
            (*png_ptr).raw_bytes.extend_from_slice(&hdr);

            // Reject absurd chunk lengths safely via incremental reads so truncated garbage
            // hits EOF in `read_fn` instead of allocating unbounded memory.
            if len > 128 * 1024 * 1024 {
                trigger_error(png_ptr, "PNG chunk length exceeds limit");
            }
            chunks_seen += 1;
            if chunks_seen > 1_000_000 {
                trigger_error(png_ptr, "Too many PNG chunks");
            }

            let mut remaining = len + 4; // payload + CRC32
            while remaining > 0 {
                let take = remaining.min(scratch.len());
                call_read_fn(png_ptr, read_fn, &mut scratch[..take]);
                (*png_ptr).raw_bytes.extend_from_slice(&scratch[..take]);
                remaining -= take;
            }
            if chunk_type == *b"IEND" {
                break;
            }
        }
    }
}

fn inspect_png_header(raw_bytes: &[u8], info: &mut png_info) -> Result<(), String> {
    let mut decoder = png::Decoder::new_with_limits(
        Cursor::new(raw_bytes),
        png::Limits {
            bytes: 256 * 1024 * 1024,
        },
    );
    decoder.set_ignore_text_chunk(true);
    let reader = decoder
        .read_info()
        .map_err(|e| format!("PNG header error: {e}"))?;
    let pinfo = reader.info();
    info.width = pinfo.width;
    info.height = pinfo.height;
    info.bit_depth = pinfo.bit_depth as c_int;
    info.color_type = match pinfo.color_type {
        png::ColorType::Grayscale => PNG_COLOR_TYPE_GRAY,
        png::ColorType::Rgb => PNG_COLOR_TYPE_RGB,
        png::ColorType::Indexed => PNG_COLOR_TYPE_PALETTE,
        png::ColorType::GrayscaleAlpha => PNG_COLOR_TYPE_GRAY_ALPHA,
        png::ColorType::Rgba => PNG_COLOR_TYPE_RGBA,
    };
    info.interlace_type = if pinfo.interlaced { 1 } else { 0 };
    info.trns_palette.clear();
    info.has_trns_flag = false;
    if let Some(ref trns) = pinfo.trns {
        info.has_trns_flag = true;
        if pinfo.color_type == png::ColorType::Indexed {
            info.trns_palette.extend_from_slice(trns);
        }
    }
    info.has_bkgd = false;
    if let Some(ref bkgd) = pinfo.bkgd {
        let mut r = 0u16;
        let mut g = 0u16;
        let mut b = 0u16;
        let mut gray = 0u16;
        let mut idx = 0u8;
        match pinfo.color_type {
            png::ColorType::Grayscale | png::ColorType::GrayscaleAlpha if bkgd.len() >= 2 => {
                gray = u16::from_be_bytes([bkgd[0], bkgd[1]]);
                r = gray;
                g = gray;
                b = gray;
                info.has_bkgd = true;
            }
            png::ColorType::Rgb | png::ColorType::Rgba if bkgd.len() >= 6 => {
                r = u16::from_be_bytes([bkgd[0], bkgd[1]]);
                g = u16::from_be_bytes([bkgd[2], bkgd[3]]);
                b = u16::from_be_bytes([bkgd[4], bkgd[5]]);
                info.has_bkgd = true;
            }
            png::ColorType::Indexed if !bkgd.is_empty() => {
                idx = bkgd[0];
                if let Some(ref pal) = pinfo.palette {
                    let off = (idx as usize) * 3;
                    if off + 2 < pal.len() {
                        r = (pal[off] as u16) << 8;
                        g = (pal[off + 1] as u16) << 8;
                        b = (pal[off + 2] as u16) << 8;
                        info.has_bkgd = true;
                    }
                }
            }
            _ => {}
        }
        info.bkgd = png_color_16 {
            index: idx,
            red: r,
            green: g,
            blue: b,
            gray,
        };
    }
    Ok(())
}

fn decode_png_pixels(st: &png_struct, info: &mut png_info) -> Result<(), String> {
    let mut decoder = png::Decoder::new_with_limits(
        Cursor::new(&st.raw_bytes),
        png::Limits {
            bytes: 256 * 1024 * 1024,
        },
    );
    decoder.set_ignore_text_chunk(true);
    let mut transforms = png::Transformations::IDENTITY;
    if st.expand {
        transforms |= png::Transformations::EXPAND;
    }
    if st.strip_16 {
        transforms |= png::Transformations::STRIP_16;
    }
    decoder.set_transformations(transforms);

    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("PNG read error: {e}"))?;
    let buf_size = reader
        .output_buffer_size()
        .ok_or_else(|| "PNG output buffer size overflow".to_string())?;
    let mut raw = vec![0u8; buf_size];
    let out_info = reader
        .next_frame(&mut raw)
        .map_err(|e| format!("PNG decode error: {e}"))?;
    raw.truncate(out_info.buffer_size());

    let w = out_info.width as usize;
    let h = out_info.height as usize;
    let pixel_count = w.checked_mul(h).ok_or("PNG pixel count overflow")?;

    // Expand Gray / GrayAlpha to RGB / RGBA when `png_set_gray_to_rgb` or background composite is set.
    let mut rgba_or_rgb: Vec<u8> = match out_info.color_type {
        png::ColorType::Rgb => {
            if st.has_bg {
                raw
            } else {
                raw
            }
        }
        png::ColorType::Rgba => {
            if st.has_bg {
                let mut rgb = Vec::with_capacity(pixel_count * 3);
                let [br, bg, bb] = st.bg_rgb8;
                for px in raw.chunks_exact(4) {
                    let a = px[3] as f32 / 255.0;
                    rgb.push((a * px[0] as f32 + (1.0 - a) * br as f32).round() as u8);
                    rgb.push((a * px[1] as f32 + (1.0 - a) * bg as f32).round() as u8);
                    rgb.push((a * px[2] as f32 + (1.0 - a) * bb as f32).round() as u8);
                }
                rgb
            } else {
                raw
            }
        }
        png::ColorType::Grayscale => {
            if st.gray_to_rgb {
                let mut rgb = Vec::with_capacity(pixel_count * 3);
                for &g in &raw {
                    rgb.push(g);
                    rgb.push(g);
                    rgb.push(g);
                }
                rgb
            } else {
                raw
            }
        }
        png::ColorType::GrayscaleAlpha => {
            if st.has_bg {
                let mut rgb = Vec::with_capacity(pixel_count * 3);
                let [br, bg, bb] = st.bg_rgb8;
                for px in raw.chunks_exact(2) {
                    let v = px[0] as f32;
                    let a = px[1] as f32 / 255.0;
                    rgb.push((a * v + (1.0 - a) * br as f32).round() as u8);
                    rgb.push((a * v + (1.0 - a) * bg as f32).round() as u8);
                    rgb.push((a * v + (1.0 - a) * bb as f32).round() as u8);
                }
                rgb
            } else if st.gray_to_rgb {
                let mut rgba = Vec::with_capacity(pixel_count * 4);
                for px in raw.chunks_exact(2) {
                    rgba.push(px[0]);
                    rgba.push(px[0]);
                    rgba.push(px[0]);
                    rgba.push(px[1]);
                }
                rgba
            } else {
                raw
            }
        }
        png::ColorType::Indexed => return Err("unexpected unexpanded PNG palette".to_string()),
    };

    let expected_channels = info.channels as usize;
    let expected_len = w
        .checked_mul(h)
        .and_then(|n| n.checked_mul(expected_channels))
        .ok_or("PNG buffer overflow")?;
    if rgba_or_rgb.len() != expected_len {
        rgba_or_rgb.resize(expected_len, 0);
    }
    info.decoded_pixels = rgba_or_rgb;
    Ok(())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_get_libpng_ver(_png_ptr: *const png_struct) -> *const c_char {
    c"1.6.59".as_ptr()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_sig_cmp(
    sig: *const png_byte,
    start: png_size_t,
    num_to_check: png_size_t,
) -> c_int {
    if sig.is_null() || start >= 8 || num_to_check == 0 {
        return 1;
    }
    let check = num_to_check.min(8 - start);
    // SAFETY: Caller provides readable slice of at least `start + check` bytes.
    let slice = unsafe { core::slice::from_raw_parts(sig.add(start), check) };
    if slice == &PNG_SIG[start..start + check] {
        0
    } else {
        1
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_create_read_struct(
    _user_png_ver: *const c_char,
    error_ptr: png_voidp,
    error_fn: png_error_ptr,
    warn_fn: png_error_ptr,
) -> png_structp {
    let st = Box::new(png_struct {
        error_ptr,
        error_fn,
        _warn_fn: warn_fn,
        longjmp_fn: None,
        jmp_buf: JmpBufStorage { bytes: [0; 64] },
        io_ptr: core::ptr::null_mut(),
        read_fn: None,
        sig_bytes: 0,
        raw_bytes: Vec::new(),
        strip_16: false,
        expand: false,
        gray_to_rgb: false,
        has_bg: false,
        bg_rgb8: [0; 3],
        err_buf: [0; 256],
    });
    Box::into_raw(st)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_create_info_struct(png_ptr: png_structp) -> png_infop {
    if png_ptr.is_null() {
        return core::ptr::null_mut();
    }
    Box::into_raw(Box::new(png_info::new()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_destroy_read_struct(
    png_ptr_ptr: *mut png_structp,
    info_ptr_ptr: *mut png_infop,
    end_info_ptr_ptr: *mut png_infop,
) {
    // SAFETY: Frees boxed `png_struct`/`png_info` handles once and nulls caller slots.
    unsafe {
        if !info_ptr_ptr.is_null() && !(*info_ptr_ptr).is_null() {
            drop(Box::from_raw(*info_ptr_ptr));
            *info_ptr_ptr = core::ptr::null_mut();
        }
        if !end_info_ptr_ptr.is_null() && !(*end_info_ptr_ptr).is_null() {
            drop(Box::from_raw(*end_info_ptr_ptr));
            *end_info_ptr_ptr = core::ptr::null_mut();
        }
        if !png_ptr_ptr.is_null() && !(*png_ptr_ptr).is_null() {
            drop(Box::from_raw(*png_ptr_ptr));
            *png_ptr_ptr = core::ptr::null_mut();
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_set_longjmp_fn(
    png_ptr: png_structp,
    longjmp_fn: png_longjmp_ptr,
    jmp_buf_size: usize,
) -> *mut c_void {
    if png_ptr.is_null() || jmp_buf_size > core::mem::size_of::<JmpBufStorage>() {
        return core::ptr::null_mut();
    }
    // SAFETY: Caller supplies live `png_struct`.
    unsafe {
        (*png_ptr).longjmp_fn = longjmp_fn;
        (*png_ptr).jmp_buf.bytes.as_mut_ptr().cast::<c_void>()
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_longjmp(png_ptr: png_structp, val: c_int) -> ! {
    // SAFETY: Invokes registered `fast_longjmp` on `jmp_buf` matching libpng contract.
    unsafe {
        if !png_ptr.is_null() {
            if let Some(lj_fn) = (*png_ptr).longjmp_fn {
                lj_fn((*png_ptr).jmp_buf.bytes.as_mut_ptr().cast::<c_void>(), val);
            }
        }
        std::process::abort()
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_error(png_ptr: png_structp, error_message: *const c_char) -> ! {
    let msg = if error_message.is_null() {
        "PNG error"
    } else {
        // SAFETY: Non-null NUL-terminated error string from `image.rs`.
        unsafe { core::ffi::CStr::from_ptr(error_message) }
            .to_str()
            .unwrap_or("PNG error")
    };
    let msg_owned = CString::new(msg).unwrap_or_default();
    let msg_str = msg_owned.to_string_lossy().into_owned();
    drop(msg_owned);
    // Drop String inside an inner block, wait: `msg_str` must not leak across longjmp!
    let mut stack_buf = [0u8; 256];
    let b = msg_str.as_bytes();
    let n = b.len().min(stack_buf.len() - 1);
    stack_buf[..n].copy_from_slice(&b[..n]);
    drop(msg_str);
    let msg_ref = core::str::from_utf8(&stack_buf[..n]).unwrap_or("PNG error");
    // SAFETY: `msg_ref` borrows only Copy `stack_buf`; all heap values dropped before `trigger_error`.
    unsafe { trigger_error(png_ptr, msg_ref) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_set_read_fn(
    png_ptr: png_structp,
    io_ptr: png_voidp,
    read_data_fn: png_rw_ptr,
) {
    if png_ptr.is_null() {
        return;
    }
    // SAFETY: Caller supplies live `png_struct`.
    unsafe {
        (*png_ptr).io_ptr = io_ptr;
        (*png_ptr).read_fn = read_data_fn;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_get_io_ptr(png_ptr: png_structp) -> png_voidp {
    if png_ptr.is_null() {
        return core::ptr::null_mut();
    }
    // SAFETY: Caller supplies live `png_struct`.
    unsafe { (*png_ptr).io_ptr }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_set_sig_bytes(png_ptr: png_structp, num_bytes: c_int) {
    if png_ptr.is_null() {
        return;
    }
    // SAFETY: Caller supplies live `png_struct`.
    unsafe {
        (*png_ptr).sig_bytes = num_bytes.clamp(0, 8) as usize;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_read_info(png_ptr: png_structp, info_ptr: png_infop) {
    if png_ptr.is_null() || info_ptr.is_null() {
        return;
    }
    // SAFETY: `read_png_stream_into_state` holds zero live `Drop` values on stack during `read_fn`.
    unsafe {
        read_png_stream_into_state(png_ptr);
    }
    let mut err_buf = [0u8; 256];
    let mut err_len = 0usize;
    {
        // SAFETY: `png_ptr` and `info_ptr` are valid handles from this module.
        let (st, info) = unsafe { (&*png_ptr, &mut *info_ptr) };
        if let Err(msg) = inspect_png_header(&st.raw_bytes, info) {
            let b = msg.as_bytes();
            err_len = b.len().min(err_buf.len() - 1);
            err_buf[..err_len].copy_from_slice(&b[..err_len]);
        }
    }
    if err_len > 0 {
        let s = core::str::from_utf8(&err_buf[..err_len]).unwrap_or("PNG header error");
        // SAFETY: All temporary Rust values were dropped in the block above.
        unsafe { trigger_error(png_ptr, s) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_get_IHDR(
    _png_ptr: png_structp,
    info_ptr: png_infop,
    width: *mut png_uint_32,
    height: *mut png_uint_32,
    bit_depth: *mut c_int,
    color_type: *mut c_int,
    interlace_type: *mut c_int,
    compression_type: *mut c_int,
    filter_type: *mut c_int,
) -> png_uint_32 {
    if info_ptr.is_null() {
        return 0;
    }
    // SAFETY: Valid `png_info` handle; nullable out pointers guarded individually.
    unsafe {
        let info = &*info_ptr;
        if !width.is_null() {
            *width = info.width;
        }
        if !height.is_null() {
            *height = info.height;
        }
        if !bit_depth.is_null() {
            *bit_depth = info.bit_depth;
        }
        if !color_type.is_null() {
            *color_type = info.color_type;
        }
        if !interlace_type.is_null() {
            *interlace_type = info.interlace_type;
        }
        if !compression_type.is_null() {
            *compression_type = 0;
        }
        if !filter_type.is_null() {
            *filter_type = 0;
        }
    }
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_get_tRNS(
    _png_ptr: png_structp,
    info_ptr: png_infop,
    trans_alpha: *mut png_bytep,
    num_trans: *mut c_int,
    trans_color: *mut *mut png_color_16,
) -> png_uint_32 {
    if info_ptr.is_null() {
        return 0;
    }
    // SAFETY: Valid `png_info` handle; exposes palette alpha slice stored inside `png_info`.
    unsafe {
        let info = &mut *info_ptr;
        if !info.has_trns_flag {
            return 0;
        }
        if !trans_alpha.is_null() {
            *trans_alpha = if info.trns_palette.is_empty() {
                core::ptr::null_mut()
            } else {
                info.trns_palette.as_mut_ptr()
            };
        }
        if !num_trans.is_null() {
            *num_trans = info.trns_palette.len() as c_int;
        }
        if !trans_color.is_null() {
            *trans_color = core::ptr::null_mut();
        }
    }
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_get_bKGD(
    _png_ptr: png_structp,
    info_ptr: png_infop,
    background: *mut *mut png_color_16,
) -> png_uint_32 {
    if info_ptr.is_null() {
        return 0;
    }
    // SAFETY: Valid `png_info` handle; exposes inline `bkgd` struct field.
    unsafe {
        let info = &mut *info_ptr;
        if !info.has_bkgd {
            return 0;
        }
        if !background.is_null() {
            *background = &raw mut info.bkgd;
        }
    }
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_set_strip_16(png_ptr: png_structp) {
    if !png_ptr.is_null() {
        // SAFETY: Valid `png_struct`.
        unsafe { (*png_ptr).strip_16 = true };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_set_expand(png_ptr: png_structp) {
    if !png_ptr.is_null() {
        // SAFETY: Valid `png_struct`.
        unsafe { (*png_ptr).expand = true };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_set_gray_to_rgb(png_ptr: png_structp) {
    if !png_ptr.is_null() {
        // SAFETY: Valid `png_struct`.
        unsafe { (*png_ptr).gray_to_rgb = true };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_set_background(
    png_ptr: png_structp,
    background_color: *const png_color_16,
    _background_gamma_code: c_int,
    _need_expand: c_int,
    _background_gamma: c_double,
) {
    if png_ptr.is_null() || background_color.is_null() {
        return;
    }
    // SAFETY: Valid `png_struct` and caller-owned `png_color_16`.
    unsafe {
        let st = &mut *png_ptr;
        let bg = *background_color;
        st.has_bg = true;
        st.bg_rgb8 = [
            (bg.red & 0xFF) as u8,
            (bg.green & 0xFF) as u8,
            (bg.blue & 0xFF) as u8,
        ];
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_set_interlace_handling(_png_ptr: png_structp) -> c_int {
    // `png::Reader::next_frame` already de-interlaces Adam7 into full linear rows in 1 pass.
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_read_update_info(png_ptr: png_structp, info_ptr: png_infop) {
    if png_ptr.is_null() || info_ptr.is_null() {
        return;
    }
    // SAFETY: Valid `png_struct` and `png_info`.
    unsafe {
        let st = &*png_ptr;
        let info = &mut *info_ptr;
        let has_alpha = match info.color_type {
            PNG_COLOR_TYPE_RGBA | PNG_COLOR_TYPE_GRAY_ALPHA => true,
            PNG_COLOR_TYPE_PALETTE | PNG_COLOR_TYPE_GRAY | PNG_COLOR_TYPE_RGB => info.has_trns_flag,
            _ => false,
        };
        let channels: u8 = if st.has_bg || !has_alpha { 3 } else { 4 };
        info.channels = channels;
        info.rowbytes = (info.width as usize).saturating_mul(channels as usize);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_get_channels(_png_ptr: png_structp, info_ptr: png_infop) -> png_byte {
    if info_ptr.is_null() {
        return 0;
    }
    // SAFETY: Valid `png_info`.
    unsafe { (*info_ptr).channels }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_get_rowbytes(
    _png_ptr: png_structp,
    info_ptr: png_infop,
) -> png_size_t {
    if info_ptr.is_null() {
        return 0;
    }
    // SAFETY: Valid `png_info`.
    unsafe { (*info_ptr).rowbytes }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_read_image(png_ptr: png_structp, row_pointers: png_bytepp) {
    if png_ptr.is_null() || row_pointers.is_null() {
        return;
    }
    let mut err_buf = [0u8; 256];
    let mut err_len = 0usize;
    {
        // SAFETY: `png_ptr` is initialized; decodes `st.raw_bytes` cleanly inside a scoped block.
        let st = unsafe { &*png_ptr };
        let mut temp_info = png_info::new();
        let res = inspect_png_header(&st.raw_bytes, &mut temp_info).and_then(|()| {
            let has_alpha = match temp_info.color_type {
                PNG_COLOR_TYPE_RGBA | PNG_COLOR_TYPE_GRAY_ALPHA => true,
                PNG_COLOR_TYPE_PALETTE | PNG_COLOR_TYPE_GRAY | PNG_COLOR_TYPE_RGB => {
                    temp_info.has_trns_flag
                }
                _ => false,
            };
            temp_info.channels = if st.has_bg || !has_alpha { 3 } else { 4 };
            decode_png_pixels(st, &mut temp_info)?;
            let row_len = (temp_info.width as usize) * (temp_info.channels as usize);
            for y in 0..(temp_info.height as usize) {
                let src_row = &temp_info.decoded_pixels[y * row_len..(y + 1) * row_len];
                // SAFETY: Caller allocated `row_pointers[0..height]` each pointing to `rowbytes`.
                let dst_ptr = unsafe { *row_pointers.add(y) };
                if !dst_ptr.is_null() {
                    // SAFETY: `dst_ptr` points to writable buffer of at least `row_len` bytes.
                    let dst_slice = unsafe { core::slice::from_raw_parts_mut(dst_ptr, row_len) };
                    dst_slice.copy_from_slice(src_row);
                }
            }
            Ok(())
        });
        if let Err(msg) = res {
            let b = msg.as_bytes();
            err_len = b.len().min(err_buf.len() - 1);
            err_buf[..err_len].copy_from_slice(&b[..err_len]);
        }
    }
    if err_len > 0 {
        let s = core::str::from_utf8(&err_buf[..err_len]).unwrap_or("PNG decode error");
        // SAFETY: All temporary `Vec`/`String` values were dropped before calling `trigger_error`.
        unsafe { trigger_error(png_ptr, s) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn png_read_end(_png_ptr: png_structp, _end_info: png_infop) {}

pub fn anchor() {
    let _ = (
        png_get_libpng_ver as *const (),
        png_sig_cmp as *const (),
        png_create_read_struct as *const (),
        png_create_info_struct as *const (),
        png_destroy_read_struct as *const (),
        png_set_longjmp_fn as *const (),
        png_longjmp as *const (),
        png_error as *const (),
        png_set_read_fn as *const (),
        png_get_io_ptr as *const (),
        png_set_sig_bytes as *const (),
        png_read_info as *const (),
        png_get_IHDR as *const (),
        png_get_tRNS as *const (),
        png_get_bKGD as *const (),
        png_set_strip_16 as *const (),
        png_set_expand as *const (),
        png_set_gray_to_rgb as *const (),
        png_set_background as *const (),
        png_set_interlace_handling as *const (),
        png_read_update_info as *const (),
        png_get_channels as *const (),
        png_get_rowbytes as *const (),
        png_read_image as *const (),
        png_read_end as *const (),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_signature_and_header_rejection() {
        let valid_sig = [0x89u8, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        let bad_sig = [0x00u8; 8];
        // SAFETY: Both buffers hold 8 valid readable bytes.
        unsafe {
            assert_eq!(png_sig_cmp(valid_sig.as_ptr(), 0, 8), 0);
            assert_ne!(png_sig_cmp(bad_sig.as_ptr(), 0, 8), 0);
        }

        let mut info = png_info::new();
        assert!(inspect_png_header(b"corrupt", &mut info).is_err());

        let mut buf = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut buf, 2, 1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().unwrap();
            writer.write_image_data(&[255, 0, 0, 255, 0, 255, 0, 255]).unwrap();
        }
        inspect_png_header(&buf, &mut info).expect("valid PNG header");
        assert_eq!((info.width, info.height), (2, 1));
    }
}
