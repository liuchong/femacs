//! C-ABI double-buffered display list and lock-free input bridge (`C01`).
//!
//! Decouples Lisp frame updates in `dispnew` from native GPU VSync presentation
//! across macOS Metal 4, Linux Vulkan, Windows D3D12, Android Vulkan, and TTY.

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

pub mod ffi;
pub mod input;
pub mod snapshot;

pub use input::{InputEvent, InputEventKind, InputEventRing};
pub use snapshot::{
    ChromeStateView, ColorSpace, DamageRect, FrameHeader, FrameTimingStats, GlyphInstance,
    GlyphRun, ImeCandidateRect, QuadKind, QuadPrimitive, RenderCommand, RenderCommandKind,
    RenderFrameSnapshotView, ScrollOp, SliceRef, WindowSurface,
};

/// Anchor symbol so link-time dead-stripping keeps all `#[unsafe(no_mangle)]`
/// C-ABI entrypoints available for platform Swift / C++ / Kotlin frontends.
#[inline(never)]
pub fn ensure_linked() {
    let fns: [usize; 21] = [
        ffi::femacs_render_begin_frame as *const () as usize,
        ffi::femacs_render_clear_frame as *const () as usize,
        ffi::femacs_render_clear_area as *const () as usize,
        ffi::femacs_render_scroll_area as *const () as usize,
        ffi::femacs_render_push_damage as *const () as usize,
        ffi::femacs_render_push_window as *const () as usize,
        ffi::femacs_render_push_quad as *const () as usize,
        ffi::femacs_render_push_glyph_run as *const () as usize,
        ffi::femacs_render_set_chrome as *const () as usize,
        ffi::femacs_render_set_ime_cursor_rect as *const () as usize,
        ffi::femacs_render_ime_cursor_rect as *const () as usize,
        ffi::femacs_render_commit_frame as *const () as usize,
        ffi::femacs_render_drain_next_snapshot as *const () as usize,
        ffi::femacs_render_latest_snapshot as *const () as usize,
        ffi::femacs_render_snapshot_release as *const () as usize,
        ffi::femacs_render_record_frame_timing as *const () as usize,
        ffi::femacs_render_get_frame_stats as *const () as usize,
        ffi::femacs_render_destroy_frame as *const () as usize,
        ffi::femacs_input_push as *const () as usize,
        ffi::femacs_input_pop as *const () as usize,
        ffi::femacs_render_abi_version as *const () as usize,
    ];
    core::hint::black_box(fns);
}
