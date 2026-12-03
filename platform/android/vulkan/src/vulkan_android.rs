//! Vulkan 1.3 NDK `ANativeWindow` swapchain & 120Hz Choreographer pacing (`C21`).

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use ash::vk;
use femacs_render_abi::{QuadKind, RenderFrameSnapshotView};

pub const CHOREOGRAPHER_120HZ_BUDGET_NS: u64 = 8_333_333;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AndroidVulkanSurfaceSpec {
    pub width_px: u32,
    pub height_px: u32,
    pub format: vk::Format,
    pub present_mode: vk::PresentModeKHR,
    pub ltpo_target_hz: u32,
}

impl AndroidVulkanSurfaceSpec {
    pub fn for_display(width_px: u32, height_px: u32, refresh_hz: u32, hdr: bool) -> Self {
        Self {
            width_px: width_px.max(1),
            height_px: height_px.max(1),
            format: if hdr {
                vk::Format::R16G16B16A16_SFLOAT
            } else {
                vk::Format::R8G8B8A8_SRGB
            },
            present_mode: vk::PresentModeKHR::FIFO,
            ltpo_target_hz: refresh_hz.max(60),
        }
    }

    pub fn budget_ns(&self) -> u64 {
        1_000_000_000u64 / (self.ltpo_target_hz.max(60) as u64)
    }
}

#[derive(Default)]
pub struct ChoreographerStats {
    pub frame_count: u64,
    pub missed_deadlines: u64,
    pub last_vsync_ns: i64,
    pub last_frame_delta_ns: u64,
}

impl ChoreographerStats {
    pub fn on_vsync(&mut self, frame_time_ns: i64, budget_ns: u64) {
        if self.last_vsync_ns > 0 && frame_time_ns > self.last_vsync_ns {
            let delta = (frame_time_ns - self.last_vsync_ns) as u64;
            self.last_frame_delta_ns = delta;
            if delta > budget_ns.saturating_add(1_500_000) {
                self.missed_deadlines = self.missed_deadlines.saturating_add(1);
            }
        }
        self.last_vsync_ns = frame_time_ns;
        self.frame_count = self.frame_count.saturating_add(1);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AndroidRenderCounts {
    pub generation: u64,
    pub solid_quads: usize,
    pub undercurl_quads: usize,
    pub glyph_runs: usize,
}

pub fn summarize_snapshot_for_vulkan(snapshot: &RenderFrameSnapshotView) -> AndroidRenderCounts {
    let mut out = AndroidRenderCounts {
        generation: snapshot.header.generation,
        solid_quads: 0,
        undercurl_quads: 0,
        glyph_runs: snapshot.glyph_runs.len as usize,
    };
    if !snapshot.quads.ptr.is_null() && snapshot.quads.len > 0 {
        // SAFETY: Valid immutable slice backed by caller-retained `RenderFrameArena`.
        let quads = unsafe {
            core::slice::from_raw_parts(snapshot.quads.ptr, snapshot.quads.len as usize)
        };
        for q in quads {
            if q.kind == QuadKind::Undercurl as u32 {
                out.undercurl_quads += 1;
            } else {
                out.solid_quads += 1;
            }
        }
    }
    out
}

#[cfg(target_os = "android")]
pub fn probe_android_vulkan_loader() -> Result<ash::Entry, String> {
    // SAFETY: Dynamically opens `libvulkan.so` on Android NDK runtime without build-time linking.
    unsafe { ash::Entry::load() }.map_err(|e| format!("Android libvulkan load error: {e}"))
}
