//! Direct3D 12 + DirectComposition Waitable SwapChain & scRGB HDR surface driver (`C20`).

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use femacs_render_abi::{ColorSpace, QuadKind, QuadPrimitive, RenderFrameSnapshotView};

pub const DXGI_WAITABLE_OBJECT_FLAG: u32 = 0x40;
pub const DXGI_ALLOW_TEARING_FLAG: u32 = 0x800;

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DxgiSurfaceFormat {
    B8G8R8A8Unorm = 87,
    R10G10B10A2Unorm = 24,
    R16G16B16A16Float = 10,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct D3D12SwapChainDescriptor {
    pub width_px: u32,
    pub height_px: u32,
    pub buffer_count: u32,
    pub format: DxgiSurfaceFormat,
    pub flags: u32,
    pub max_frame_latency: u32,
    pub scrgb_hdr_enabled: bool,
    pub direct_composition_enabled: bool,
}

impl D3D12SwapChainDescriptor {
    pub fn from_snapshot(snapshot: &RenderFrameSnapshotView, allow_tearing: bool) -> Self {
        let hdr = matches!(
            snapshot.header.color_space,
            x if x == ColorSpace::ExtendedLinearDisplayP3 as u32 || x == ColorSpace::Hdr10Pq as u32
        );
        let mut flags = DXGI_WAITABLE_OBJECT_FLAG;
        if allow_tearing {
            flags |= DXGI_ALLOW_TEARING_FLAG;
        }
        Self {
            width_px: snapshot.header.viewport_w_px.max(1),
            height_px: snapshot.header.viewport_h_px.max(1),
            buffer_count: 3,
            format: if hdr {
                DxgiSurfaceFormat::R16G16B16A16Float
            } else {
                DxgiSurfaceFormat::B8G8R8A8Unorm
            },
            flags,
            max_frame_latency: 1,
            scrgb_hdr_enabled: hdr,
            direct_composition_enabled: true,
        }
    }
}

#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct D3D12QuadPrimitiveGpu {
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

impl D3D12QuadPrimitiveGpu {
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
pub struct D3D12GlyphInstanceGpu {
    pub dst_rect_px: [f32; 4],
    pub uv_rect: [f32; 4],
    pub rgba: [f32; 4],
    pub atlas_kind: u32,
    pub flags: u32,
    pub _pad: [f32; 2],
}

#[derive(Default)]
pub struct D3D12FrameBatch {
    pub solid_quads: Vec<D3D12QuadPrimitiveGpu>,
    pub undercurl_quads: Vec<D3D12QuadPrimitiveGpu>,
}

impl D3D12FrameBatch {
    pub fn from_snapshot(snapshot: &RenderFrameSnapshotView) -> Self {
        let mut out = Self::default();
        if !snapshot.quads.ptr.is_null() && snapshot.quads.len > 0 {
            // SAFETY: Valid immutable slice retained inside caller's `RenderFrameArena`.
            let quads = unsafe {
                core::slice::from_raw_parts(snapshot.quads.ptr, snapshot.quads.len as usize)
            };
            for q in quads {
                let gpu = D3D12QuadPrimitiveGpu::from_abi(q);
                if q.kind == QuadKind::Undercurl as u32 {
                    out.undercurl_quads.push(gpu);
                } else {
                    out.solid_quads.push(gpu);
                }
            }
        }
        out
    }
}

#[cfg(windows)]
pub mod runtime {
    use super::*;
    use windows::core::Result as WinResult;
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
    use windows::Win32::Graphics::Direct3D12::{
        D3D12CreateDevice, ID3D12CommandQueue, ID3D12Device, D3D12_COMMAND_LIST_TYPE_DIRECT,
        D3D12_COMMAND_QUEUE_DESC,
    };
    use windows::Win32::Graphics::DirectComposition::{DCompositionCreateDevice, IDCompositionDevice};
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, IDXGIFactory4, DXGI_CREATE_FACTORY_FLAGS};

    pub struct LiveD3D12Device {
        pub factory: IDXGIFactory4,
        pub device: ID3D12Device,
        pub queue: ID3D12CommandQueue,
        pub dcomp: IDCompositionDevice,
    }

    impl LiveD3D12Device {
        pub fn create() -> WinResult<Self> {
            // SAFETY: Standard Win32 DXGI/D3D12/DComp initialization on active GUI thread.
            unsafe {
                let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
                let mut device: Option<ID3D12Device> = None;
                D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device)?;
                let device = device.expect("D3D12CreateDevice yielded device");
                let queue_desc = D3D12_COMMAND_QUEUE_DESC {
                    Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                    ..Default::default()
                };
                let queue: ID3D12CommandQueue = device.CreateCommandQueue(&queue_desc)?;
                let dcomp: IDCompositionDevice = DCompositionCreateDevice(None)?;
                Ok(Self {
                    factory,
                    device,
                    queue,
                    dcomp,
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use femacs_render_abi::SliceRef;

    #[test]
    fn d3d12_swapchain_hdr_tearing_and_abi_alignment() {
        assert_eq!(core::mem::align_of::<D3D12QuadPrimitiveGpu>(), 16);
        assert_eq!(core::mem::align_of::<D3D12GlyphInstanceGpu>(), 16);

        let mut snap = RenderFrameSnapshotView::default();
        snap.header.viewport_w_px = 2560;
        snap.header.viewport_h_px = 1440;
        snap.header.color_space = ColorSpace::ExtendedLinearDisplayP3 as u32;
        let hdr_desc = D3D12SwapChainDescriptor::from_snapshot(&snap, true);
        assert_eq!(hdr_desc.format, DxgiSurfaceFormat::R16G16B16A16Float);
        assert!(hdr_desc.scrgb_hdr_enabled);
        assert_ne!(hdr_desc.flags & DXGI_WAITABLE_OBJECT_FLAG, 0);
        assert_ne!(hdr_desc.flags & DXGI_ALLOW_TEARING_FLAG, 0);

        snap.header.color_space = ColorSpace::Srgb as u32;
        let srgb_desc = D3D12SwapChainDescriptor::from_snapshot(&snap, false);
        assert_eq!(srgb_desc.format, DxgiSurfaceFormat::B8G8R8A8Unorm);
        assert!(!srgb_desc.scrgb_hdr_enabled);
        assert_eq!(srgb_desc.flags & DXGI_ALLOW_TEARING_FLAG, 0);
    }

    #[test]
    fn d3d12_frame_batch_splits_undercurls_from_solid_quads() {
        let quads = [
            QuadPrimitive {
                kind: QuadKind::Selection as u32,
                ..QuadPrimitive::default()
            },
            QuadPrimitive {
                kind: QuadKind::Undercurl as u32,
                ..QuadPrimitive::default()
            },
        ];
        let mut snap = RenderFrameSnapshotView::default();
        snap.quads = SliceRef {
            ptr: quads.as_ptr(),
            len: quads.len() as u32,
            _pad: 0,
        };
        let batch = D3D12FrameBatch::from_snapshot(&snap);
        assert_eq!(batch.solid_quads.len(), 1);
        assert_eq!(batch.undercurl_quads.len(), 1);
    }
}
