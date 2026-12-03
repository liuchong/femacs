//! JNI surface, Choreographer vsync, InputConnection, and IME anchor bridge (`C21`).

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use std::sync::Mutex;

use femacs_render_abi::ffi::{
    femacs_input_push, femacs_render_ime_cursor_rect, femacs_render_latest_snapshot,
    femacs_render_snapshot_release,
};
use femacs_render_abi::{ImeCandidateRect, InputEvent};
use jni::objects::{JClass, JIntArray, JObject, JString};
use jni::sys::{jfloat, jint, jlong};
use jni::JNIEnv;

use crate::vulkan_android::{summarize_snapshot_for_vulkan, AndroidVulkanSurfaceSpec, ChoreographerStats};

static SURFACE_STATE: Mutex<(Option<AndroidVulkanSurfaceSpec>, ChoreographerStats)> =
    Mutex::new((None, ChoreographerStats {
        frame_count: 0,
        missed_deadlines: 0,
        last_vsync_ns: 0,
        last_frame_delta_ns: 0,
    }));

#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_femacs_FemacsVulkanSurface_nativeSurfaceCreated(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    _surface: JObject<'_>,
    width: jint,
    height: jint,
    refresh_hz: jint,
) {
    if let Ok(mut guard) = SURFACE_STATE.lock() {
        guard.0 = Some(AndroidVulkanSurfaceSpec::for_display(
            width.max(1) as u32,
            height.max(1) as u32,
            refresh_hz.max(60) as u32,
            true,
        ));
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_femacs_FemacsVulkanSurface_nativeSurfaceChanged(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    width: jint,
    height: jint,
    refresh_hz: jint,
) {
    if let Ok(mut guard) = SURFACE_STATE.lock() {
        guard.0 = Some(AndroidVulkanSurfaceSpec::for_display(
            width.max(1) as u32,
            height.max(1) as u32,
            refresh_hz.max(60) as u32,
            true,
        ));
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_femacs_FemacsVulkanSurface_nativeSurfaceDestroyed(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) {
    if let Ok(mut guard) = SURFACE_STATE.lock() {
        guard.0 = None;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_femacs_FemacsVulkanSurface_nativeOnChoreographerFrame(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    frame_id: jlong,
    frame_time_ns: jlong,
) -> jlong {
    let budget = if let Ok(mut guard) = SURFACE_STATE.lock() {
        let b = guard.0.map(|s| s.budget_ns()).unwrap_or(8_333_333);
        guard.1.on_vsync(frame_time_ns, b);
        b
    } else {
        8_333_333
    };
    let _ = budget;
    let snap = femacs_render_latest_snapshot(frame_id.max(0) as u64);
    if !snap.is_null() {
        // SAFETY: `snap` is non-null from `femacs_render_latest_snapshot` until `femacs_render_snapshot_release`.
        let view = unsafe { &*snap };
        let counts = summarize_snapshot_for_vulkan(view);
        // SAFETY: Releases the exact snapshot view pointer obtained from `femacs_render_latest_snapshot`.
        unsafe { femacs_render_snapshot_release(snap) };
        return counts.generation as jlong;
    }
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_femacs_FemacsVulkanSurface_nativePushInputEvent(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    kind: jint,
    keycode: jint,
    modifiers: jint,
    delta_x: jfloat,
    delta_y: jfloat,
    text: JString<'_>,
) {
    let mut ev = InputEvent {
        kind: kind.max(0) as u32,
        keycode: keycode.max(0) as u32,
        modifiers: modifiers.max(0) as u32,
        delta_x,
        delta_y,
        ..InputEvent::default()
    };
    if !text.is_null() {
        if let Ok(s) = env.get_string(&text) {
            if let Ok(utf8) = s.to_str() {
                let b = utf8.as_bytes();
                let n = b.len().min(ev.utf8_inline.len());
                ev.utf8_inline[..n].copy_from_slice(&b[..n]);
                ev.utf8_len = n as u32;
            }
        }
    }
    // SAFETY: `ev` is a stack-initialized `InputEvent` passed across the C-ABI for copy-push.
    unsafe { femacs_input_push(&raw const ev) };
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_org_femacs_FemacsVulkanSurface_nativeQueryImeAnchor(
    env: JNIEnv<'_>,
    _class: JClass<'_>,
    frame_id: jlong,
    out_rect: JIntArray<'_>,
) -> jint {
    let mut rect = ImeCandidateRect::default();
    // SAFETY: `rect` is a valid aligned stack `ImeCandidateRect` out-parameter.
    let ok = unsafe { femacs_render_ime_cursor_rect(frame_id.max(0) as u64, &raw mut rect) };
    if ok && !out_rect.is_null() {
        let vals = [
            rect.x.round() as i32,
            rect.y.round() as i32,
            rect.w.round() as i32,
            rect.h.round() as i32,
        ];
        let _ = env.set_int_array_region(&out_rect, 0, &vals);
        return 1;
    }
    0
}
