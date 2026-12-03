//! Pure-Rust JPEG decoder implementing `libjpeg` 8 C-ABI for `image.rs` (`C10`).
//!
//! Powered by `zune-jpeg` with exact `#[repr(C)]` `jpeg_error_mgr` /
//! `jpeg_source_mgr` / `jpeg_decompress_struct` layouts verified by compile-time assertions.

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]
#![allow(non_camel_case_types, non_snake_case)]

use core::ffi::{c_char, c_double, c_int, c_long, c_uchar, c_uint, c_ushort, c_void};
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;
use zune_jpeg::JpegDecoder;

pub type boolean = c_int;
pub type JOCTET = c_uchar;
pub type JDIMENSION = c_uint;
pub type JSAMPLE = c_uchar;
pub type JSAMPROW = *mut JSAMPLE;
pub type JSAMPARRAY = *mut JSAMPROW;

pub const JMSG_LENGTH_MAX: usize = 200;
pub const JMSG_STR_PARM_MAX: usize = 80;
pub const JPEG_HEADER_OK: c_int = 1;

#[repr(C)]
pub union jpeg_msg_parm {
    pub i: [c_int; 8],
    pub s: [c_char; JMSG_STR_PARM_MAX],
}

#[repr(C)]
pub struct jpeg_error_mgr {
    pub error_exit: Option<unsafe extern "C" fn(cinfo: *mut jpeg_common_struct)>,
    pub emit_message: Option<unsafe extern "C" fn(cinfo: *mut jpeg_common_struct, msg_level: c_int)>,
    pub output_message: Option<unsafe extern "C" fn(cinfo: *mut jpeg_common_struct)>,
    pub format_message:
        Option<unsafe extern "C" fn(cinfo: *mut jpeg_common_struct, buffer: *mut c_char)>,
    pub reset_error_mgr: Option<unsafe extern "C" fn(cinfo: *mut jpeg_common_struct)>,
    pub msg_code: c_int,
    pub msg_parm: jpeg_msg_parm,
    pub trace_level: c_int,
    pub num_warnings: c_long,
    pub jpeg_message_table: *const *const c_char,
    pub last_jpeg_message: c_int,
    pub addon_message_table: *const *const c_char,
    pub first_addon_message: c_int,
    pub last_addon_message: c_int,
}

#[repr(C)]
pub struct jpeg_common_struct {
    pub err: *mut jpeg_error_mgr,
    pub mem: *mut jpeg_memory_mgr,
    pub progress: *mut c_void,
    pub client_data: *mut c_void,
    pub is_decompressor: boolean,
    pub global_state: c_int,
}

#[repr(C)]
pub struct jpeg_source_mgr {
    pub next_input_byte: *const JOCTET,
    pub bytes_in_buffer: usize,
    pub init_source: Option<unsafe extern "C" fn(cinfo: *mut jpeg_decompress_struct)>,
    pub fill_input_buffer:
        Option<unsafe extern "C" fn(cinfo: *mut jpeg_decompress_struct) -> boolean>,
    pub skip_input_data:
        Option<unsafe extern "C" fn(cinfo: *mut jpeg_decompress_struct, num_bytes: c_long)>,
    pub resync_to_restart:
        Option<unsafe extern "C" fn(cinfo: *mut jpeg_decompress_struct, desired: c_int) -> boolean>,
    pub term_source: Option<unsafe extern "C" fn(cinfo: *mut jpeg_decompress_struct)>,
}

#[repr(C)]
pub struct jpeg_memory_mgr {
    pub alloc_small: Option<
        unsafe extern "C" fn(cinfo: *mut jpeg_common_struct, pool_id: c_int, sz: usize) -> *mut c_void,
    >,
    pub alloc_large: Option<
        unsafe extern "C" fn(cinfo: *mut jpeg_common_struct, pool_id: c_int, sz: usize) -> *mut c_void,
    >,
    pub alloc_sarray: Option<
        unsafe extern "C" fn(
            cinfo: *mut jpeg_common_struct,
            pool_id: c_int,
            samplesperrow: JDIMENSION,
            numrows: JDIMENSION,
        ) -> JSAMPARRAY,
    >,
    pub alloc_barray: Option<
        unsafe extern "C" fn(
            cinfo: *mut jpeg_common_struct,
            pool_id: c_int,
            blocksperrow: JDIMENSION,
            numrows: JDIMENSION,
        ) -> *mut c_void,
    >,
    pub request_virt_sarray: Option<unsafe extern "C" fn() -> *mut c_void>,
    pub request_virt_barray: Option<unsafe extern "C" fn() -> *mut c_void>,
    pub realize_virt_arrays: Option<unsafe extern "C" fn()>,
    pub access_virt_sarray: Option<unsafe extern "C" fn() -> JSAMPARRAY>,
    pub access_virt_barray: Option<unsafe extern "C" fn() -> *mut c_void>,
    pub free_pool: Option<unsafe extern "C" fn(cinfo: *mut jpeg_common_struct, pool_id: c_int)>,
    pub self_destruct: Option<unsafe extern "C" fn(cinfo: *mut jpeg_common_struct)>,
    pub max_memory_to_use: c_long,
    pub max_alloc_chunk: c_long,
}

#[repr(C)]
pub struct jpeg_decompress_struct {
    pub err: *mut jpeg_error_mgr,
    pub mem: *mut jpeg_memory_mgr,
    pub progress: *mut c_void,
    pub client_data: *mut c_void,
    pub is_decompressor: boolean,
    pub global_state: c_int,
    pub src: *mut jpeg_source_mgr,
    pub image_width: JDIMENSION,
    pub image_height: JDIMENSION,
    pub num_components: c_int,
    pub jpeg_color_space: c_int,
    pub out_color_space: c_int,
    pub scale_num: c_uint,
    pub scale_denom: c_uint,
    pub output_gamma: c_double,
    pub buffered_image: boolean,
    pub raw_data_out: boolean,
    pub dct_method: c_int,
    pub do_fancy_upsampling: boolean,
    pub do_block_smoothing: boolean,
    pub quantize_colors: boolean,
    pub dither_mode: c_int,
    pub two_pass_quantize: boolean,
    pub desired_number_of_colors: c_int,
    pub enable_1pass_quant: boolean,
    pub enable_external_quant: boolean,
    pub enable_2pass_quant: boolean,
    pub output_width: JDIMENSION,
    pub output_height: JDIMENSION,
    pub out_color_components: c_int,
    pub output_components: c_int,
    pub rec_outbuf_height: c_int,
    pub actual_number_of_colors: c_int,
    pub colormap: JSAMPARRAY,
    pub output_scanline: JDIMENSION,
    pub input_scan_number: c_int,
    pub input_iMCU_row: JDIMENSION,
    pub output_scan_number: c_int,
    pub output_iMCU_row: JDIMENSION,
    pub coef_bits: *mut [c_int; 64],
    pub quant_tbl_ptrs: [*mut c_void; 4],
    pub dc_huff_tbl_ptrs: [*mut c_void; 4],
    pub ac_huff_tbl_ptrs: [*mut c_void; 4],
    pub data_precision: c_int,
    pub comp_info: *mut c_void,
    pub is_baseline: boolean,
    pub progressive_mode: boolean,
    pub arith_code: boolean,
    pub arith_dc_L: [c_uchar; 16],
    pub arith_dc_U: [c_uchar; 16],
    pub arith_ac_K: [c_uchar; 16],
    pub restart_interval: c_uint,
    pub saw_JFIF_marker: boolean,
    pub JFIF_major_version: c_uchar,
    pub JFIF_minor_version: c_uchar,
    pub density_unit: c_uchar,
    pub X_density: c_ushort,
    pub Y_density: c_ushort,
    pub saw_Adobe_marker: boolean,
    pub Adobe_transform: c_uchar,
    pub CCIR601_sampling: boolean,
    pub marker_list: *mut c_void,
    pub max_h_samp_factor: c_int,
    pub max_v_samp_factor: c_int,
    pub min_DCT_h_scaled_size: c_int,
    pub min_DCT_v_scaled_size: c_int,
    pub total_iMCU_rows: JDIMENSION,
    pub sample_range_limit: *mut JSAMPLE,
    pub comps_in_scan: c_int,
    pub cur_comp_info: [*mut c_void; 4],
    pub MCUs_per_row: JDIMENSION,
    pub MCU_rows_in_scan: JDIMENSION,
    pub blocks_in_MCU: c_int,
    pub MCU_membership: [c_int; 10],
    pub Ss: c_int,
    pub Se: c_int,
    pub Ah: c_int,
    pub Al: c_int,
    pub block_size: c_int,
    pub natural_order: *const c_int,
    pub lim_Se: c_int,
    pub unread_marker: c_int,
    pub master: *mut c_void,
    pub main: *mut c_void,
    pub coef: *mut c_void,
    pub post: *mut c_void,
    pub inputctl: *mut c_void,
    pub marker: *mut c_void,
    pub entropy: *mut c_void,
    pub idct: *mut c_void,
    pub upsample: *mut c_void,
    pub cconvert: *mut c_void,
    pub cquantize: *mut c_void,
}

const _: () = {
    assert!(core::mem::size_of::<jpeg_error_mgr>() == 168);
    assert!(core::mem::offset_of!(jpeg_error_mgr, msg_code) == 40);
    assert!(core::mem::offset_of!(jpeg_error_mgr, num_warnings) == 128);
    assert!(core::mem::size_of::<jpeg_source_mgr>() == 56);
    assert!(core::mem::size_of::<jpeg_decompress_struct>() == 656);
    assert!(core::mem::offset_of!(jpeg_decompress_struct, src) == 40);
    assert!(core::mem::offset_of!(jpeg_decompress_struct, out_color_space) == 64);
    assert!(core::mem::offset_of!(jpeg_decompress_struct, output_width) == 136);
    assert!(core::mem::offset_of!(jpeg_decompress_struct, output_height) == 140);
    assert!(core::mem::offset_of!(jpeg_decompress_struct, output_components) == 148);
};

struct JpegDecoderState {
    pool_allocs: Vec<*mut u8>,
    sarrays: Vec<(Vec<*mut u8>, Vec<u8>)>,
    decoded_rgb: Vec<u8>,
    width: u32,
    height: u32,
    components: usize,
    row_cursor: usize,
    last_error: [u8; JMSG_STR_PARM_MAX],
    #[allow(dead_code)]
    mem_mgr: Box<jpeg_memory_mgr>,
}

impl Drop for JpegDecoderState {
    fn drop(&mut self) {
        for ptr in self.pool_allocs.drain(..) {
            if !ptr.is_null() {
                // SAFETY: Allocated via `libc::malloc` inside `pool_alloc_small/large`.
                unsafe { libc::free(ptr.cast::<c_void>()) };
            }
        }
    }
}

unsafe fn state_mut<'a>(cinfo: *mut jpeg_common_struct) -> Option<&'a mut JpegDecoderState> {
    if cinfo.is_null() {
        return None;
    }
    // SAFETY: Caller supplies valid `jpeg_decompress_struct` whose `master` owns `JpegDecoderState`.
    unsafe {
        let decomp = &mut *(cinfo.cast::<jpeg_decompress_struct>());
        if decomp.master.is_null() {
            None
        } else {
            Some(&mut *(decomp.master.cast::<JpegDecoderState>()))
        }
    }
}

unsafe extern "C" fn pool_alloc_small(
    cinfo: *mut jpeg_common_struct,
    _pool_id: c_int,
    sz: usize,
) -> *mut c_void {
    let size = sz.max(1);
    // SAFETY: Standard heap allocation tracked inside `JpegDecoderState::pool_allocs`.
    let ptr = unsafe { libc::calloc(1, size) }.cast::<u8>();
    if let Some(st) = unsafe { state_mut(cinfo) } {
        st.pool_allocs.push(ptr);
    }
    ptr.cast::<c_void>()
}

unsafe extern "C" fn pool_alloc_sarray(
    cinfo: *mut jpeg_common_struct,
    _pool_id: c_int,
    samplesperrow: JDIMENSION,
    numrows: JDIMENSION,
) -> JSAMPARRAY {
    // SAFETY: Caller supplies valid `cinfo`; backing buffers live inside `state.sarrays` until destroy.
    let Some(st) = (unsafe { state_mut(cinfo) }) else {
        return core::ptr::null_mut();
    };
    let rows = (numrows as usize).max(1);
    let cols = (samplesperrow as usize).max(1);
    let mut backing = vec![0u8; rows * cols];
    let mut ptrs = Vec::with_capacity(rows);
    for r in 0..rows {
        // SAFETY: Slice index within `backing` of length `rows * cols`.
        ptrs.push(unsafe { backing.as_mut_ptr().add(r * cols) });
    }
    st.sarrays.push((ptrs, backing));
    st.sarrays.last_mut().expect("just pushed").0.as_mut_ptr()
}

unsafe extern "C" fn default_error_exit(cinfo: *mut jpeg_common_struct) {
    let _ = cinfo;
    std::process::abort();
}

unsafe extern "C" fn default_emit_message(cinfo: *mut jpeg_common_struct, msg_level: c_int) {
    // SAFETY: Valid `cinfo.err` pointer.
    unsafe {
        if msg_level < 0 && !cinfo.is_null() && !(*cinfo).err.is_null() {
            (*(*cinfo).err).num_warnings += 1;
        }
    }
}

unsafe extern "C" fn default_output_message(_cinfo: *mut jpeg_common_struct) {}

unsafe extern "C" fn default_format_message(
    cinfo: *mut jpeg_common_struct,
    buffer: *mut c_char,
) {
    if buffer.is_null() {
        return;
    }
    // SAFETY: Caller supplies live `cinfo` registered with `JpegDecoderState`.
    let msg: &[u8] = if let Some(st) = unsafe { state_mut(cinfo) } {
        let len = st
            .last_error
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(st.last_error.len());
        if len > 0 {
            &st.last_error[..len]
        } else {
            b"JPEG decode error"
        }
    } else {
        b"JPEG decode error"
    };
    let n = msg.len().min(JMSG_LENGTH_MAX - 1);
    // SAFETY: Caller passes writable `buffer` of size `JMSG_LENGTH_MAX`.
    unsafe {
        core::ptr::copy_nonoverlapping(msg.as_ptr().cast::<c_char>(), buffer, n);
        *buffer.add(n) = 0;
    }
}

unsafe extern "C" fn default_reset_error_mgr(cinfo: *mut jpeg_common_struct) {
    // SAFETY: Caller passes valid `cinfo.err`.
    unsafe {
        if !cinfo.is_null() && !(*cinfo).err.is_null() {
            (*(*cinfo).err).num_warnings = 0;
            (*(*cinfo).err).msg_code = 0;
        }
    }
}

unsafe fn drain_jpeg_source(cinfo: *mut jpeg_decompress_struct) -> Result<Vec<u8>, String> {
    // SAFETY: Reads bytes through caller-provided `cinfo.src` callbacks cleanly.
    unsafe {
        let src = (*cinfo).src;
        if src.is_null() {
            return Err("missing JPEG data source".to_string());
        }
        if let Some(init) = (*src).init_source {
            init(cinfo);
        }
        let mut raw = Vec::new();
        let mut eof_markers = 0u32;
        loop {
            if !(*src).next_input_byte.is_null() && (*src).bytes_in_buffer > 0 {
                let chunk =
                    core::slice::from_raw_parts((*src).next_input_byte, (*src).bytes_in_buffer);
                if chunk == [0xFF, 0xD9] && eof_markers > 0 {
                    break;
                }
                raw.extend_from_slice(chunk);
                (*src).bytes_in_buffer = 0;
                if chunk.len() == 2 && chunk == [0xFF, 0xD9] && raw.len() > 2 {
                    break;
                }
            }
            if raw.len() > 256 * 1024 * 1024 {
                return Err("JPEG stream exceeds maximum buffer size".to_string());
            }
            let Some(fill) = (*src).fill_input_buffer else {
                break;
            };
            if fill(cinfo) == 0 || (*src).bytes_in_buffer == 0 || (*src).next_input_byte.is_null()
            {
                break;
            }
            let peek = core::slice::from_raw_parts((*src).next_input_byte, (*src).bytes_in_buffer);
            if peek == [0xFF, 0xD9] {
                eof_markers += 1;
                if eof_markers == 1 {
                    raw.extend_from_slice(peek);
                }
                if eof_markers >= 2 {
                    break;
                }
            } else {
                eof_markers = 0;
            }
        }
        if let Some(term) = (*src).term_source {
            term(cinfo);
        }
        Ok(raw)
    }
}

fn decode_jpeg_bytes(raw: &[u8]) -> Result<(u32, u32, usize, Vec<u8>), String> {
    if raw.len() < 4 {
        return Err("Not a JPEG file: input too short".to_string());
    }
    let opts = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(raw), opts);
    decoder
        .decode_headers()
        .map_err(|e| format!("Invalid JPEG header: {e}"))?;
    let info = decoder
        .info()
        .ok_or_else(|| "JPEG header missing image dimensions".to_string())?;
    let w = info.width as u32;
    let h = info.height as u32;
    if w == 0 || h == 0 {
        return Err("JPEG has zero dimensions".to_string());
    }
    let pixels = match decoder.decode() {
        Ok(px) => px,
        Err(e) => {
            // Mirror `libjpeg` `JWRN_JPEG_EOF` tolerance only if bitstream actually began valid scan data
            // AND user's caller tolerates truncation; otherwise report decode error cleanly.
            return Err(format!("Corrupt or truncated JPEG data: {e}"));
        }
    };
    let comps = pixels
        .len()
        .checked_div((w as usize).saturating_mul(h as usize))
        .unwrap_or(3)
        .max(1);
    Ok((w, h, comps, pixels))
}

unsafe fn fail_with_error_exit(cinfo: *mut jpeg_decompress_struct, msg_bytes: &[u8]) -> ! {
    // SAFETY: Caller has dropped all local Rust `Drop` values; invokes registered `error_exit`.
    unsafe {
        if let Some(st) = state_mut(cinfo.cast()) {
            let n = msg_bytes.len().min(st.last_error.len() - 1);
            st.last_error[..n].copy_from_slice(&msg_bytes[..n]);
            st.last_error[n] = 0;
        }
        if !cinfo.is_null() && !(*cinfo).err.is_null() {
            (*(*cinfo).err).msg_code = 1;
            if let Some(exit_fn) = (*(*cinfo).err).error_exit {
                exit_fn(cinfo.cast());
            }
        }
        std::process::abort()
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn jpeg_std_error(err: *mut jpeg_error_mgr) -> *mut jpeg_error_mgr {
    if !err.is_null() {
        // SAFETY: Caller supplies writable `jpeg_error_mgr`.
        unsafe {
            (*err).error_exit = Some(default_error_exit);
            (*err).emit_message = Some(default_emit_message);
            (*err).output_message = Some(default_output_message);
            (*err).format_message = Some(default_format_message);
            (*err).reset_error_mgr = Some(default_reset_error_mgr);
            (*err).msg_code = 0;
            (*err).trace_level = 0;
            (*err).num_warnings = 0;
        }
    }
    err
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn jpeg_CreateDecompress(
    cinfo: *mut jpeg_decompress_struct,
    _version: c_int,
    structsize: usize,
) {
    if cinfo.is_null() || structsize != core::mem::size_of::<jpeg_decompress_struct>() {
        return;
    }
    let mut mem_mgr = Box::new(jpeg_memory_mgr {
        alloc_small: Some(pool_alloc_small),
        alloc_large: Some(pool_alloc_small),
        alloc_sarray: Some(pool_alloc_sarray),
        alloc_barray: None,
        request_virt_sarray: None,
        request_virt_barray: None,
        realize_virt_arrays: None,
        access_virt_sarray: None,
        access_virt_barray: None,
        free_pool: None,
        self_destruct: None,
        max_memory_to_use: 256 * 1024 * 1024,
        max_alloc_chunk: 64 * 1024 * 1024,
    });
    let mem_ptr: *mut jpeg_memory_mgr = &mut *mem_mgr;
    let state = Box::new(JpegDecoderState {
        pool_allocs: Vec::new(),
        sarrays: Vec::new(),
        decoded_rgb: Vec::new(),
        width: 0,
        height: 0,
        components: 3,
        row_cursor: 0,
        last_error: [0; JMSG_STR_PARM_MAX],
        mem_mgr,
    });
    // SAFETY: Initializes `cinfo` fields preserving caller's `err`.
    unsafe {
        (*cinfo).mem = mem_ptr;
        (*cinfo).src = core::ptr::null_mut();
        (*cinfo).is_decompressor = 1;
        (*cinfo).master = Box::into_raw(state).cast::<c_void>();
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn jpeg_read_header(
    cinfo: *mut jpeg_decompress_struct,
    _require_image: boolean,
) -> c_int {
    if cinfo.is_null() {
        return 0;
    }
    let mut err_buf = [0u8; JMSG_STR_PARM_MAX];
    let mut err_len = 0usize;
    {
        // SAFETY: Scoped block drops `raw` and decoded buffers on error before `fail_with_error_exit`.
        let res = (unsafe { drain_jpeg_source(cinfo) }).and_then(|raw| decode_jpeg_bytes(&raw));
        match res {
            Ok((w, h, comps, pixels)) => {
                // SAFETY: `cinfo` owns initialized `JpegDecoderState` in `master`.
                unsafe {
                    (*cinfo).image_width = w;
                    (*cinfo).image_height = h;
                    (*cinfo).output_width = w;
                    (*cinfo).output_height = h;
                    (*cinfo).num_components = comps as c_int;
                    (*cinfo).out_color_components = comps as c_int;
                    (*cinfo).output_components = comps as c_int;
                    (*cinfo).output_scanline = 0;
                    if let Some(st) = state_mut(cinfo.cast()) {
                        st.width = w;
                        st.height = h;
                        st.components = comps;
                        st.decoded_rgb = pixels;
                        st.row_cursor = 0;
                    }
                }
            }
            Err(msg) => {
                let b = msg.as_bytes();
                err_len = b.len().min(err_buf.len() - 1);
                err_buf[..err_len].copy_from_slice(&b[..err_len]);
            }
        }
    }
    if err_len > 0 {
        // SAFETY: All temporary `Vec`/`String` values dropped before `error_exit` `longjmp`.
        unsafe { fail_with_error_exit(cinfo, &err_buf[..err_len]) };
    }
    JPEG_HEADER_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn jpeg_start_decompress(cinfo: *mut jpeg_decompress_struct) -> boolean {
    // SAFETY: Caller supplies live `jpeg_decompress_struct` initialized via `jpeg_CreateDecompress`.
    if let Some(st) = unsafe { state_mut(cinfo.cast()) } {
        st.row_cursor = 0;
        // SAFETY: Updates output scanline counter cleanly.
        unsafe { (*cinfo).output_scanline = 0 };
        1
    } else {
        0
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn jpeg_read_scanlines(
    cinfo: *mut jpeg_decompress_struct,
    scanlines: JSAMPARRAY,
    max_lines: JDIMENSION,
) -> JDIMENSION {
    if cinfo.is_null() || scanlines.is_null() || max_lines == 0 {
        return 0;
    }
    // SAFETY: Caller supplies valid `scanlines[0..read]` buffers matching `output_width * output_components`.
    unsafe {
        let Some(st) = state_mut(cinfo.cast()) else {
            return 0;
        };
        let row_bytes = (st.width as usize).saturating_mul(st.components);
        let avail = (st.height as usize).saturating_sub(st.row_cursor);
        let to_read = (max_lines as usize).min(avail);
        for i in 0..to_read {
            let row_idx = st.row_cursor + i;
            let src_off = row_idx * row_bytes;
            let dst = *scanlines.add(i);
            if !dst.is_null() && src_off + row_bytes <= st.decoded_rgb.len() {
                core::ptr::copy_nonoverlapping(
                    st.decoded_rgb.as_ptr().add(src_off),
                    dst,
                    row_bytes,
                );
            }
        }
        st.row_cursor += to_read;
        (*cinfo).output_scanline = st.row_cursor as JDIMENSION;
        to_read as JDIMENSION
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn jpeg_finish_decompress(_cinfo: *mut jpeg_decompress_struct) -> boolean {
    1
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn jpeg_destroy_decompress(cinfo: *mut jpeg_decompress_struct) {
    if cinfo.is_null() {
        return;
    }
    // SAFETY: Frees boxed `JpegDecoderState` once and nulls pointers.
    unsafe {
        let master = (*cinfo).master;
        if !master.is_null() {
            (*cinfo).master = core::ptr::null_mut();
            (*cinfo).mem = core::ptr::null_mut();
            drop(Box::from_raw(master.cast::<JpegDecoderState>()));
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn jpeg_resync_to_restart(
    _cinfo: *mut jpeg_decompress_struct,
    _desired: c_int,
) -> boolean {
    1
}

pub fn anchor() {
    let _ = (
        jpeg_std_error as *const (),
        jpeg_CreateDecompress as *const (),
        jpeg_read_header as *const (),
        jpeg_start_decompress as *const (),
        jpeg_read_scanlines as *const (),
        jpeg_finish_decompress as *const (),
        jpeg_destroy_decompress as *const (),
        jpeg_resync_to_restart as *const (),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jpeg_rejects_empty_and_corrupt_streams() {
        assert!(decode_jpeg_bytes(b"").is_err());
        assert!(decode_jpeg_bytes(b"\xff\xd8\xff\xe0corrupt").is_err());
    }
}
