//! Pure-Rust modern terminal renderer (`femacs-tty`) retiring external `-lncurses` (`C22`).

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

pub mod ffi;
pub mod protocol;
pub mod screen;
pub mod terminfo;

pub fn ensure_linked() {
    ffi::anchor();
}
