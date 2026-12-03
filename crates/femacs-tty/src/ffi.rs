//! C-ABI entrypoints linking `femacs-tty` into `lisp-vm` (`term.rs` & `keyboard.rs`) (`C22`).

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use core::ffi::{c_char, CStr};

use crate::protocol::{
    decode_csi_u, detect_capabilities, encode_apc_rgba, encode_osc52_set, encode_osc8_hyperlink,
    encode_sixel_rgba,
};

#[unsafe(no_mangle)]
pub unsafe extern "C" fn femacs_tty_capabilities_for_term(
    term_ptr: *const c_char,
    colorterm_ptr: *const c_char,
) -> u32 {
    let term_name = if term_ptr.is_null() {
        ""
    } else {
        // SAFETY: Caller passes NUL-terminated terminal name string.
        unsafe { CStr::from_ptr(term_ptr) }.to_str().unwrap_or("")
    };
    let colorterm = if colorterm_ptr.is_null() {
        None
    } else {
        // SAFETY: Caller passes NUL-terminated `COLORTERM` environment value.
        unsafe { CStr::from_ptr(colorterm_ptr) }.to_str().ok()
    };
    detect_capabilities(term_name, colorterm).0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn femacs_tty_decode_csi_u(
    ptr: *const u8,
    len: usize,
    out_code: *mut u32,
    out_mods: *mut u32,
    out_event_type: *mut u8,
) -> usize {
    if ptr.is_null() || len == 0 {
        return 0;
    }
    // SAFETY: Caller supplies readable `len`-byte input buffer slice.
    let bytes = unsafe { core::slice::from_raw_parts(ptr, len) };
    let Some(ev) = decode_csi_u(bytes) else {
        return 0;
    };
    if !out_code.is_null() {
        // SAFETY: Caller provides writable `out_code` pointer.
        unsafe { *out_code = ev.codepoint };
    }
    if !out_mods.is_null() {
        // SAFETY: Caller provides writable `out_mods` pointer.
        unsafe { *out_mods = ev.modifiers };
    }
    if !out_event_type.is_null() {
        // SAFETY: Caller provides writable `out_event_type` pointer.
        unsafe { *out_event_type = ev.event_type };
    }
    ev.consumed
}

fn alloc_c_buf(mut vec: Vec<u8>, out_len: *mut usize) -> *mut u8 {
    let len = vec.len();
    if !out_len.is_null() {
        // SAFETY: Caller provides valid `out_len` pointer.
        unsafe { *out_len = len };
    }
    if len == 0 {
        return core::ptr::null_mut();
    }
    vec.shrink_to_fit();
    let ptr = vec.as_mut_ptr();
    core::mem::forget(vec);
    ptr
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn femacs_tty_encode_osc52(
    sel: u8,
    data: *const u8,
    len: usize,
    out_len: *mut usize,
) -> *mut u8 {
    let bytes = if data.is_null() || len == 0 {
        &[][..]
    } else {
        // SAFETY: Caller passes readable `data[..len]`.
        unsafe { core::slice::from_raw_parts(data, len) }
    };
    alloc_c_buf(encode_osc52_set(sel, bytes), out_len)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn femacs_tty_encode_osc8(
    url: *const u8,
    url_len: usize,
    text: *const u8,
    text_len: usize,
    id: *const u8,
    id_len: usize,
    out_len: *mut usize,
) -> *mut u8 {
    let url_s = if url.is_null() || url_len == 0 {
        ""
    } else {
        // SAFETY: Caller passes readable `url[..url_len]`.
        core::str::from_utf8(unsafe { core::slice::from_raw_parts(url, url_len) }).unwrap_or("")
    };
    let text_s = if text.is_null() || text_len == 0 {
        ""
    } else {
        // SAFETY: Caller passes readable `text[..text_len]`.
        core::str::from_utf8(unsafe { core::slice::from_raw_parts(text, text_len) }).unwrap_or("")
    };
    let id_s = if id.is_null() || id_len == 0 {
        None
    } else {
        // SAFETY: Caller passes readable `id[..id_len]`.
        core::str::from_utf8(unsafe { core::slice::from_raw_parts(id, id_len) }).ok()
    };
    alloc_c_buf(encode_osc8_hyperlink(url_s, text_s, id_s), out_len)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn femacs_tty_encode_sixel(
    rgba: *const u8,
    rgba_len: usize,
    w: u32,
    h: u32,
    out_len: *mut usize,
) -> *mut u8 {
    if rgba.is_null() || rgba_len == 0 {
        return alloc_c_buf(Vec::new(), out_len);
    }
    // SAFETY: Caller passes readable `rgba[..rgba_len]`.
    let bytes = unsafe { core::slice::from_raw_parts(rgba, rgba_len) };
    alloc_c_buf(encode_sixel_rgba(bytes, w, h), out_len)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn femacs_tty_encode_apc(
    rgba: *const u8,
    rgba_len: usize,
    w: u32,
    h: u32,
    image_id: u32,
    out_len: *mut usize,
) -> *mut u8 {
    if rgba.is_null() || rgba_len == 0 {
        return alloc_c_buf(Vec::new(), out_len);
    }
    // SAFETY: Caller passes readable `rgba[..rgba_len]`.
    let bytes = unsafe { core::slice::from_raw_parts(rgba, rgba_len) };
    alloc_c_buf(encode_apc_rgba(bytes, w, h, image_id), out_len)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn femacs_tty_free_buf(ptr: *mut u8, len: usize) {
    if !ptr.is_null() && len > 0 {
        // SAFETY: Buffer originated from `alloc_c_buf` with capacity == len.
        drop(unsafe { Vec::from_raw_parts(ptr, len, len) });
    }
}

pub fn anchor() {
    let _ = (
        femacs_tty_capabilities_for_term as *const (),
        femacs_tty_decode_csi_u as *const (),
        femacs_tty_encode_osc52 as *const (),
        femacs_tty_encode_osc8 as *const (),
        femacs_tty_encode_sixel as *const (),
        femacs_tty_encode_apc as *const (),
        femacs_tty_free_buf as *const (),
    );
}
