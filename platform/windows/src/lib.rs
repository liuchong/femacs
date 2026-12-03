//! Windows WinUI 3 + Win32/TSF + Direct3D 12 + DirectWrite Native Frontend (`C20`).

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use femacs_render_abi::RenderFrameSnapshotView;

pub mod d3d12;
pub mod dwrite_atlas;
pub mod tsf_ime;

pub struct WindowsNativeFrontend {
    pub tsf: tsf_ime::WinTsfBridge,
    pub atlas: dwrite_atlas::DirectWriteAtlas,
}

impl Default for WindowsNativeFrontend {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowsNativeFrontend {
    pub fn new() -> Self {
        Self {
            tsf: tsf_ime::WinTsfBridge::default(),
            atlas: dwrite_atlas::DirectWriteAtlas::new(2048, 2048),
        }
    }

    pub fn prepare_swapchain(
        &self,
        snapshot: &RenderFrameSnapshotView,
        allow_tearing: bool,
    ) -> d3d12::D3D12SwapChainDescriptor {
        d3d12::D3D12SwapChainDescriptor::from_snapshot(snapshot, allow_tearing)
    }

    pub fn prepare_frame(&self, snapshot: &RenderFrameSnapshotView) -> d3d12::D3D12FrameBatch {
        d3d12::D3D12FrameBatch::from_snapshot(snapshot)
    }
}
