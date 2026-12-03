//! Android Vulkan 1.3 NDK + Jetpack Compose Native Frontend (`C21`).

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use femacs_render_abi::RenderFrameSnapshotView;

pub mod jni_bridge;
pub mod vulkan_android;

pub struct AndroidVulkanFrontend {
    pub spec: vulkan_android::AndroidVulkanSurfaceSpec,
    pub choreographer: vulkan_android::ChoreographerStats,
}

impl AndroidVulkanFrontend {
    pub fn new(width_px: u32, height_px: u32, refresh_hz: u32) -> Self {
        Self {
            spec: vulkan_android::AndroidVulkanSurfaceSpec::for_display(
                width_px, height_px, refresh_hz, true,
            ),
            choreographer: vulkan_android::ChoreographerStats::default(),
        }
    }

    pub fn summarize_frame(&self, snapshot: &RenderFrameSnapshotView) -> vulkan_android::AndroidRenderCounts {
        vulkan_android::summarize_snapshot_for_vulkan(snapshot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use femacs_render_abi::{QuadKind, QuadPrimitive, SliceRef};

    #[test]
    fn android_vulkan_frontend_tracks_120hz_budget_and_snapshot_counts() {
        let frontend = AndroidVulkanFrontend::new(1080, 2400, 120);
        assert_eq!(frontend.spec.ltpo_target_hz, 120);
        assert_eq!(
            vulkan_android::CHOREOGRAPHER_120HZ_BUDGET_NS,
            8_333_333
        );
        let quads = [QuadPrimitive {
            kind: QuadKind::Undercurl as u32,
            ..QuadPrimitive::default()
        }];
        let mut snap = RenderFrameSnapshotView::default();
        snap.header.viewport_w_px = 1080;
        snap.header.viewport_h_px = 2400;
        snap.quads = SliceRef {
            ptr: quads.as_ptr(),
            len: quads.len() as u32,
            _pad: 0,
        };
        let counts = frontend.summarize_frame(&snap);
        assert_eq!(counts.undercurl_quads, 1);
    }
}
