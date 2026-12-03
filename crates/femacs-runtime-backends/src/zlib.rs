//! Pure-Rust Zlib / Gzip decompression backend powered by `zlib-rs` (`C12`).
//!
//! Exports `inflateInit2_`, `inflate`, and `inflateEnd` for
//! `crates/lisp-vm/src/ported/src/decompress.rs` with zero C `-lz` linkage.

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use core::ffi::{c_char, c_int, c_uchar, c_uint, c_ulong, c_void};
use core::mem::MaybeUninit;
use zlib_rs::{Inflate, InflateError, InflateFlush, Status};

pub type Bytef = c_uchar;
pub type uInt = c_uint;
pub type uLong = c_ulong;
pub type voidpf = *mut c_void;

pub const Z_OK: c_int = 0;
pub const Z_STREAM_END: c_int = 1;
pub const Z_NEED_DICT: c_int = 2;
pub const Z_STREAM_ERROR: c_int = -2;
pub const Z_DATA_ERROR: c_int = -3;
pub const Z_MEM_ERROR: c_int = -4;
pub const Z_BUF_ERROR: c_int = -5;
pub const Z_VERSION_ERROR: c_int = -6;

pub const Z_NO_FLUSH: c_int = 0;
pub const Z_PARTIAL_FLUSH: c_int = 1;
pub const Z_SYNC_FLUSH: c_int = 2;
pub const Z_FULL_FLUSH: c_int = 3;
pub const Z_FINISH: c_int = 4;
pub const Z_BLOCK: c_int = 5;
pub const Z_TREES: c_int = 6;

#[repr(C)]
pub struct z_stream {
    pub next_in: *mut Bytef,
    pub avail_in: uInt,
    pub total_in: uLong,
    pub next_out: *mut Bytef,
    pub avail_out: uInt,
    pub total_out: uLong,
    pub msg: *const c_char,
    pub state: *mut c_void,
    pub zalloc: Option<unsafe extern "C" fn(voidpf, uInt, uInt) -> voidpf>,
    pub zfree: Option<unsafe extern "C" fn(voidpf, voidpf)>,
    pub opaque: voidpf,
    pub data_type: c_int,
    pub adler: uLong,
    pub reserved: uLong,
}

fn map_window_bits(window_bits: c_int) -> Result<(bool, u8), c_int> {
    if window_bits == 0 {
        return Ok((true, 0));
    }
    if window_bits < 0 {
        let bits = -window_bits;
        if (8..=15).contains(&bits) {
            return Ok((false, bits as u8));
        }
        return Err(Z_STREAM_ERROR);
    }
    let low = window_bits & 15;
    let high = window_bits & !15;
    if !(8..=15).contains(&low) && !(window_bits == 16 || window_bits == 32) {
        return Err(Z_STREAM_ERROR);
    }
    match high {
        0 | 16 | 32 => Ok((true, window_bits as u8)),
        _ => Err(Z_STREAM_ERROR),
    }
}

fn map_flush(flush: c_int) -> Result<InflateFlush, c_int> {
    match flush {
        Z_NO_FLUSH | Z_PARTIAL_FLUSH => Ok(InflateFlush::NoFlush),
        Z_SYNC_FLUSH | Z_FULL_FLUSH => Ok(InflateFlush::SyncFlush),
        Z_FINISH => Ok(InflateFlush::Finish),
        Z_BLOCK => Ok(InflateFlush::Block),
        Z_TREES => Ok(InflateFlush::Trees),
        _ => Err(Z_STREAM_ERROR),
    }
}

/// Pure-Rust implementation of zlib `inflateInit2_`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inflateInit2_(
    strm: *mut z_stream,
    window_bits: c_int,
    version: *const c_char,
    stream_size: c_int,
) -> c_int {
    if strm.is_null() {
        return Z_STREAM_ERROR;
    }
    if stream_size != core::mem::size_of::<z_stream>() as c_int {
        return Z_VERSION_ERROR;
    }
    if version.is_null() {
        return Z_VERSION_ERROR;
    }
    // SAFETY: Caller passed a non-null `version` C string with expected length >= 1.
    let major = unsafe { *version as u8 };
    if major != b'1' {
        return Z_VERSION_ERROR;
    }
    let Ok((expect_header, wbits)) = map_window_bits(window_bits) else {
        return Z_STREAM_ERROR;
    };
    let state = Box::new(Inflate::new(expect_header, wbits));
    // SAFETY: Caller owns valid mutable `strm` matching `z_stream` layout verified above.
    unsafe {
        (*strm).total_in = 0;
        (*strm).total_out = 0;
        (*strm).msg = core::ptr::null();
        (*strm).state = Box::into_raw(state).cast::<c_void>();
    }
    Z_OK
}

/// Pure-Rust implementation of zlib `inflate`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inflate(strm: *mut z_stream, flush: c_int) -> c_int {
    if strm.is_null() {
        return Z_STREAM_ERROR;
    }
    let Ok(flush_mode) = map_flush(flush) else {
        return Z_STREAM_ERROR;
    };
    // SAFETY: Caller supplies initialized `z_stream` with boxed `Inflate` stored in `state`.
    unsafe {
        let s = &mut *strm;
        if s.state.is_null() {
            return Z_STREAM_ERROR;
        }
        let inf = &mut *(s.state.cast::<Inflate>());

        let input: &[u8] = if s.avail_in == 0 || s.next_in.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(s.next_in, s.avail_in as usize)
        };
        let output: &mut [MaybeUninit<u8>] = if s.avail_out == 0 || s.next_out.is_null() {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(s.next_out.cast::<MaybeUninit<u8>>(), s.avail_out as usize)
        };

        let before_in = inf.total_in();
        let before_out = inf.total_out();
        let res = inf.decompress_uninit(input, output, flush_mode);
        let consumed = (inf.total_in() - before_in) as usize;
        let produced = (inf.total_out() - before_out) as usize;

        if !s.next_in.is_null() && consumed > 0 {
            s.next_in = s.next_in.add(consumed);
        }
        s.avail_in = s.avail_in.saturating_sub(consumed as uInt);
        s.total_in = s.total_in.wrapping_add(consumed as uLong);

        if !s.next_out.is_null() && produced > 0 {
            s.next_out = s.next_out.add(produced);
        }
        s.avail_out = s.avail_out.saturating_sub(produced as uInt);
        s.total_out = s.total_out.wrapping_add(produced as uLong);

        match res {
            Ok(Status::Ok) => Z_OK,
            Ok(Status::StreamEnd) => Z_STREAM_END,
            Ok(Status::BufError) => Z_BUF_ERROR,
            Err(InflateError::NeedDict { dict_id }) => {
                s.adler = dict_id as uLong;
                Z_NEED_DICT
            }
            Err(InflateError::StreamError) => Z_STREAM_ERROR,
            Err(InflateError::DataError) => {
                s.msg = c"data error".as_ptr();
                Z_DATA_ERROR
            }
            Err(InflateError::MemError) => Z_MEM_ERROR,
        }
    }
}

/// Pure-Rust implementation of zlib `inflateEnd`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inflateEnd(strm: *mut z_stream) -> c_int {
    if strm.is_null() {
        return Z_STREAM_ERROR;
    }
    // SAFETY: Caller passes valid `z_stream`; frees boxed `Inflate` once and clears `state`.
    unsafe {
        let state = (*strm).state;
        if !state.is_null() {
            (*strm).state = core::ptr::null_mut();
            drop(Box::from_raw(state.cast::<Inflate>()));
        }
    }
    Z_OK
}

pub fn anchor() {
    let _ = (
        inflateInit2_ as *const (),
        inflate as *const (),
        inflateEnd as *const (),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::MaybeUninit;

    #[test]
    fn zlib_inflate_stream_and_trailing_input_accounting() {
        // Minimal valid zlib stream for b"hello" followed by 4 trailing bytes b"TAIL".
        let compressed_plus_tail: &[u8] = &[
            0x78, 0x9c, 0xcb, 0x48, 0xcd, 0xc9, 0xc9, 0x07, 0x00, 0x06, 0x2c, 0x02, 0x15,
            b'T', b'A', b'I', b'L',
        ];
        let mut out = [0u8; 32];
        // SAFETY: Test owns local `z_stream` and contiguous static/stack slices, ended cleanly via `inflateEnd`.
        unsafe {
            let mut strm: z_stream = MaybeUninit::zeroed().assume_init();
            strm.next_in = compressed_plus_tail.as_ptr().cast_mut();
            strm.avail_in = compressed_plus_tail.len() as uInt;
            strm.next_out = out.as_mut_ptr();
            strm.avail_out = out.len() as uInt;
            assert_eq!(
                inflateInit2_(&raw mut strm, 15 + 32, c"1.3".as_ptr(), core::mem::size_of::<z_stream>() as c_int),
                Z_OK
            );
            assert_eq!(inflate(&raw mut strm, Z_NO_FLUSH), Z_STREAM_END);
            assert_eq!(strm.total_out, 5);
            assert_eq!(strm.avail_in, 4);
            assert_eq!(&out[..5], b"hello");
            assert_eq!(inflateEnd(&raw mut strm), Z_OK);
        }

        // Corrupt stream must yield Z_DATA_ERROR cleanly.
        let bad: &[u8] = &[0x78, 0x9c, 0xff, 0xff, 0xff];
        // SAFETY: Same self-contained stack `z_stream` contract on `bad` input.
        unsafe {
            let mut strm: z_stream = MaybeUninit::zeroed().assume_init();
            strm.next_in = bad.as_ptr().cast_mut();
            strm.avail_in = bad.len() as uInt;
            strm.next_out = out.as_mut_ptr();
            strm.avail_out = out.len() as uInt;
            assert_eq!(
                inflateInit2_(&raw mut strm, 15 + 32, c"1.3".as_ptr(), core::mem::size_of::<z_stream>() as c_int),
                Z_OK
            );
            assert_eq!(inflate(&raw mut strm, Z_NO_FLUSH), Z_DATA_ERROR);
            assert_eq!(inflateEnd(&raw mut strm), Z_OK);
        }
    }
}
