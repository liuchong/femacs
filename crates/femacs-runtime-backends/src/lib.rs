//! Pure-Rust editor runtime backends retiring external C dynamic libraries (`C09–C13`).

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]
#![allow(non_camel_case_types, non_snake_case)]

pub mod image_gif;
pub mod image_jpeg;
pub mod image_png;
pub mod image_svg;
pub mod image_webp;
pub mod lcms;
pub mod lcms_math;
pub mod terminfo;
pub mod terminfo_db;
pub mod tls_crypto;
pub mod tls_ffi;
pub mod tls_session;
pub mod tls_x509;
pub mod treesit;
pub mod xml;
pub mod xml_ffi;
pub mod zlib;

/// Retain every C-ABI runtime backend symbol in final host binaries (`temacs`).
pub fn ensure_linked() {
    zlib::anchor();
    lcms::anchor();
    xml_ffi::anchor();
    image_png::anchor();
    image_jpeg::anchor();
    image_webp::anchor();
    terminfo::anchor();
    treesit::anchor();
    tls_ffi::anchor();
}
