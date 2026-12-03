//! Linux Pure-Rust Wayland + Vulkan 1.3+ Native Frontend (`C19`).

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use femacs_render_abi::{QuadPrimitive, RenderFrameSnapshotView};

pub mod text_atlas;
pub mod vulkan;
pub mod wayland;

#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct QuadPrimitiveGpu {
    pub rgba: [f32; 4],
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub clip_x: f32,
    pub clip_y: f32,
    pub clip_w: f32,
    pub clip_h: f32,
    pub corner_radius: f32,
    pub p0: f32,
    pub p1: f32,
    pub p2: f32,
    pub resource_id: u64,
    pub kind: u32,
    pub flags: u32,
}

impl QuadPrimitiveGpu {
    pub fn from_abi(q: &QuadPrimitive) -> Self {
        Self {
            rgba: q.rgba,
            x: q.x,
            y: q.y,
            w: q.w,
            h: q.h,
            clip_x: q.clip_x,
            clip_y: q.clip_y,
            clip_w: q.clip_w,
            clip_h: q.clip_h,
            corner_radius: q.corner_radius,
            p0: q.p0,
            p1: q.p1,
            p2: q.p2,
            resource_id: q.resource_id,
            kind: q.kind,
            flags: q.flags,
        }
    }
}

#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GlyphDrawInstanceGpu {
    pub dst_rect_px: [f32; 4],
    pub uv_rect: [f32; 4],
    pub rgba: [f32; 4],
    pub atlas_kind: u32,
    pub flags: u32,
    pub _pad: [f32; 2],
}

pub struct LinuxWaylandVulkanFrontend {
    pub wayland: wayland::WaylandClientState,
    pub atlas: text_atlas::GlyphShelfAtlas,
}

impl Default for LinuxWaylandVulkanFrontend {
    fn default() -> Self {
        Self::new()
    }
}

impl LinuxWaylandVulkanFrontend {
    pub fn new() -> Self {
        Self {
            wayland: wayland::WaylandClientState::new(),
            atlas: text_atlas::GlyphShelfAtlas::new(2048, 2048),
        }
    }

    pub fn prepare_frame(&self, snapshot: &RenderFrameSnapshotView) -> vulkan::VulkanDrawBatch {
        vulkan::VulkanDrawBatch::build_from_snapshot(snapshot)
    }
}
