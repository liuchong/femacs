//! C-ABI entrypoints exported to native platform GUI & GPU frontends (`C01`).

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use core::ffi::c_void;
use std::sync::Arc;

use crate::input::{InputEvent, global_input_ring};
use crate::snapshot::{
    DamageRect, FrameTimingStats, GlyphInstance, GlyphRun, ImeCandidateRect, QuadKind,
    QuadPrimitive, RenderFrameArena, RenderFrameSnapshotView, ScrollOp, WindowSurface,
    global_store,
};

fn box_view_from_arc(arena: Arc<RenderFrameArena>) -> *const RenderFrameSnapshotView {
    let view = arena.view();
    let _leaked = Arc::into_raw(arena);
    Box::into_raw(Box::new(view))
}

#[unsafe(no_mangle)]
pub extern "C" fn femacs_render_begin_frame(
    frame_id: u64,
    viewport_w_px: u32,
    viewport_h_px: u32,
    scale_factor: f32,
    edr_headroom: f32,
    color_space: u32,
) {
    global_store().begin_frame(
        frame_id,
        viewport_w_px,
        viewport_h_px,
        scale_factor,
        edr_headroom,
        color_space,
    );
}

#[unsafe(no_mangle)]
pub extern "C" fn femacs_render_clear_frame(
    frame_id: u64,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
) {
    global_store().clear_frame(frame_id, [r, g, b, a]);
}

#[unsafe(no_mangle)]
pub extern "C" fn femacs_render_clear_area(
    frame_id: u64,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    clip_x: f32,
    clip_y: f32,
    clip_w: f32,
    clip_h: f32,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
) {
    global_store().clear_area(
        frame_id,
        QuadPrimitive {
            rgba: [r, g, b, a],
            x,
            y,
            w,
            h,
            clip_x,
            clip_y,
            clip_w,
            clip_h,
            corner_radius: 0.0,
            p0: 0.0,
            p1: 0.0,
            p2: 0.0,
            resource_id: 0,
            kind: QuadKind::ClearArea as u32,
            flags: 0,
        },
    );
}

#[unsafe(no_mangle)]
pub extern "C" fn femacs_render_scroll_area(
    frame_id: u64,
    src_x: f32,
    src_y: f32,
    w: f32,
    h: f32,
    dst_x: f32,
    dst_y: f32,
) {
    global_store().push_scroll(
        frame_id,
        ScrollOp {
            src_x,
            src_y,
            w,
            h,
            dst_x,
            dst_y,
        },
    );
}

#[unsafe(no_mangle)]
pub extern "C" fn femacs_render_push_damage(
    frame_id: u64,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    flags: u32,
) {
    global_store().push_damage(frame_id, DamageRect { x, y, w, h, flags });
}

#[unsafe(no_mangle)]
pub extern "C" fn femacs_render_push_window(
    frame_id: u64,
    window_id: u64,
    clip_x: f32,
    clip_y: f32,
    clip_w: f32,
    clip_h: f32,
    scroll_offset_px: f32,
    flags: u32,
) {
    global_store().push_window(
        frame_id,
        WindowSurface {
            window_id,
            clip_x,
            clip_y,
            clip_w,
            clip_h,
            scroll_offset_px,
            flags,
        },
    );
}

/// SAFETY: Caller passes valid `quad` pointer (non-null).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn femacs_render_push_quad(frame_id: u64, quad: *const QuadPrimitive) {
    if quad.is_null() {
        return;
    }
    // SAFETY: Caller guarantees `quad` points to a readable `QuadPrimitive`.
    let q = unsafe { *quad };
    global_store().push_quad(frame_id, q);
}

/// SAFETY: Caller passes non-null `run`, and `instances` valid for `count` elements (if `count > 0`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn femacs_render_push_glyph_run(
    frame_id: u64,
    run: *const GlyphRun,
    instances: *const GlyphInstance,
    count: u32,
) {
    if run.is_null() || instances.is_null() || count == 0 {
        return;
    }
    // SAFETY: Caller guarantees `run` is valid and `instances` covers `count` items.
    let (r, slice) = unsafe { (*run, core::slice::from_raw_parts(instances, count as usize)) };
    global_store().push_glyph_run(frame_id, r, slice);
}

/// SAFETY: `title_ptr`/`echo_ptr` when non-null must be valid UTF-8 slices for their byte lengths.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn femacs_render_set_chrome(
    frame_id: u64,
    title_ptr: *const u8,
    title_len: u32,
    echo_ptr: *const u8,
    echo_len: u32,
    dirty: u32,
    alpha: f32,
    dark_mode: u32,
    tab_count: u32,
) {
    let title = if !title_ptr.is_null() && title_len > 0 {
        // SAFETY: Caller guarantees `title_ptr` covers `title_len` readable bytes.
        let bytes = unsafe { core::slice::from_raw_parts(title_ptr, title_len as usize) };
        Some(String::from_utf8_lossy(bytes).into_owned())
    } else if !title_ptr.is_null() {
        Some(String::new())
    } else {
        None
    };

    let echo = if !echo_ptr.is_null() && echo_len > 0 {
        // SAFETY: Caller guarantees `echo_ptr` covers `echo_len` readable bytes.
        let bytes = unsafe { core::slice::from_raw_parts(echo_ptr, echo_len as usize) };
        Some(String::from_utf8_lossy(bytes).into_owned())
    } else if !echo_ptr.is_null() {
        Some(String::new())
    } else {
        None
    };

    global_store().set_chrome(
        frame_id,
        title.as_deref(),
        echo.as_deref(),
        dirty != 0,
        alpha,
        dark_mode != 0,
        tab_count,
    );
}

#[unsafe(no_mangle)]
pub extern "C" fn femacs_render_set_ime_cursor_rect(
    frame_id: u64,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    valid: u32,
) {
    global_store().set_ime_cursor_rect(
        frame_id,
        ImeCandidateRect {
            x,
            y,
            w,
            h,
            valid,
            _pad: 0,
        },
    );
}

#[unsafe(no_mangle)]
pub extern "C" fn femacs_render_commit_frame(frame_id: u64) -> u64 {
    global_store().commit_frame(frame_id).unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn femacs_render_drain_next_snapshot(
    frame_id: u64,
) -> *const RenderFrameSnapshotView {
    match global_store().drain_next_snapshot(frame_id) {
        Some(arena) => box_view_from_arc(arena),
        None => core::ptr::null(),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn femacs_render_latest_snapshot(frame_id: u64) -> *const RenderFrameSnapshotView {
    match global_store().latest_snapshot(frame_id) {
        Some(arena) => box_view_from_arc(arena),
        None => core::ptr::null(),
    }
}

/// SAFETY: `view` must either be null or a pointer returned by `femacs_render_drain_next_snapshot`
/// or `femacs_render_latest_snapshot` that has not yet been released.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn femacs_render_snapshot_release(view: *const RenderFrameSnapshotView) {
    if view.is_null() {
        return;
    }
    // SAFETY: `view` was allocated via `Box::into_raw`, and `arena_handle` via `Arc::into_raw`.
    let boxed = unsafe { Box::from_raw(view as *mut RenderFrameSnapshotView) };
    if !boxed.arena_handle.is_null() {
        let _arena: Arc<RenderFrameArena> =
            unsafe { Arc::from_raw(boxed.arena_handle as *const RenderFrameArena) };
    }
}

/// SAFETY: If `out_rect` is non-null it must be writable for `ImeCandidateRect`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn femacs_render_ime_cursor_rect(
    frame_id: u64,
    out_rect: *mut ImeCandidateRect,
) -> bool {
    if out_rect.is_null() {
        return false;
    }
    match global_store().ime_cursor_rect(frame_id) {
        Some(rect) => {
            // SAFETY: Caller guarantees `out_rect` is valid for writing.
            unsafe { *out_rect = rect };
            true
        }
        None => false,
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn femacs_render_record_frame_timing(frame_id: u64, cpu_ns: u64, gpu_ns: u64) {
    global_store().record_frame_timing(frame_id, cpu_ns, gpu_ns);
}

/// SAFETY: If `out_stats` is non-null it must be writable for `FrameTimingStats`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn femacs_render_get_frame_stats(
    frame_id: u64,
    out_stats: *mut FrameTimingStats,
) -> bool {
    if out_stats.is_null() {
        return false;
    }
    // SAFETY: Caller guarantees `out_stats` is valid for writing.
    unsafe { *out_stats = global_store().frame_stats(frame_id) };
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn femacs_render_destroy_frame(frame_id: u64) {
    global_store().destroy_frame(frame_id);
}

/// SAFETY: If `event` is non-null it must point to a readable `InputEvent`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn femacs_input_push(event: *const InputEvent) -> bool {
    if event.is_null() {
        return false;
    }
    // SAFETY: Caller guarantees `event` is valid for reading.
    let ev = unsafe { *event };
    global_input_ring().push(ev)
}

/// SAFETY: If `out_event` is non-null it must point to a writable `InputEvent`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn femacs_input_pop(out_event: *mut InputEvent) -> bool {
    if out_event.is_null() {
        return false;
    }
    match global_input_ring().pop() {
        Some(ev) => {
            // SAFETY: Caller guarantees `out_event` is valid for writing.
            unsafe { *out_event = ev };
            true
        }
        None => false,
    }
}

/// Keep signature explicit for future opaque resource retain hooks.
#[unsafe(no_mangle)]
pub extern "C" fn femacs_render_abi_version() -> u32 {
    1
}

#[allow(dead_code)]
fn _assert_c_void_pointer_size() {
    let _ = core::mem::size_of::<*const c_void>();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_frame_lifecycle_and_snapshot_release_roundtrip() {
        let fid = 0xDEAD_BEEF_1234_u64;
        femacs_render_begin_frame(fid, 1280, 720, 2.0, 2.0, 2);
        femacs_render_clear_frame(fid, 0.1, 0.2, 0.3, 1.0);
        let title = b"FEmacs Test";
        let echo = b"Echo Test";
        // SAFETY: `title` and `echo` are static byte slices valid for their lengths.
        unsafe {
            femacs_render_set_chrome(
                fid,
                title.as_ptr(),
                title.len() as u32,
                echo.as_ptr(),
                echo.len() as u32,
                1,
                1.0,
                1,
                2,
            );
        }
        femacs_render_set_ime_cursor_rect(fid, 12.0, 34.0, 8.0, 18.0, 1);

        let run = GlyphRun {
            font_handle: 7,
            font_size_px: 14.0,
            scale_factor: 2.0,
            rgba: [1.0, 1.0, 1.0, 1.0],
            clip_x: 0.0,
            clip_y: 0.0,
            clip_w: 640.0,
            clip_h: 360.0,
            flags: 0,
            glyph_offset: 0,
            glyph_count: 1,
            _pad: 0,
        };
        let glyphs = [GlyphInstance {
            glyph_id: 65,
            flags: 0,
            pos_x: 10.0,
            pos_y: 20.0,
            advance_x: 8.0,
            subpixel_bin: 2,
        }];
        // SAFETY: `run` and `glyphs` are stack-allocated for the duration of this synchronous copy.
        unsafe {
            femacs_render_push_glyph_run(fid, &run, glyphs.as_ptr(), glyphs.len() as u32);
        }

        let gen_id = femacs_render_commit_frame(fid);
        assert!(gen_id >= 1);

        let snap_ptr = femacs_render_drain_next_snapshot(fid);
        assert!(!snap_ptr.is_null());
        // SAFETY: `snap_ptr` is non-null from `femacs_render_drain_next_snapshot` and stays valid until released.
        let snap = unsafe { *snap_ptr };
        assert_eq!(snap.header.generation, gen_id);
        assert_eq!(snap.glyph_runs.len, 1);
        assert_eq!(snap.glyphs.len, 1);
        assert_eq!(snap.chrome.title_len, title.len() as u32);
        assert_eq!(snap.ime_cursor.valid, 1);

        // SAFETY: `snap_ptr` is released exactly once matching `drain_next_snapshot`.
        unsafe { femacs_render_snapshot_release(snap_ptr) };
        femacs_render_destroy_frame(fid);
        assert_eq!(femacs_render_abi_version(), 1);
    }
}
