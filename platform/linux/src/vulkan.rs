//! Vulkan 1.3+ Dynamic Rendering + Timeline Semaphore renderer (`C19`).

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use ash::vk;
use femacs_render_abi::{ColorSpace, QuadKind, RenderFrameSnapshotView};

use crate::{GlyphDrawInstanceGpu, QuadPrimitiveGpu};

pub const VULKAN_API_TARGET: u32 = vk::API_VERSION_1_3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VulkanSurfaceConfig {
    pub format: vk::Format,
    pub color_space: vk::ColorSpaceKHR,
    pub present_mode: vk::PresentModeKHR,
    pub dynamic_rendering: bool,
    pub timeline_semaphores: bool,
}

/// Rank surface formats prioritizing 10-bit/16-bit HDR & P3 over sRGB fallback.
pub fn select_swapchain_format(
    available: &[vk::SurfaceFormatKHR],
    preferred: ColorSpace,
) -> (vk::Format, vk::ColorSpaceKHR) {
    let want_hdr = matches!(
        preferred,
        ColorSpace::ExtendedLinearDisplayP3 | ColorSpace::Hdr10Pq | ColorSpace::DisplayP3
    );
    if want_hdr {
        for sf in available {
            if sf.format == vk::Format::R16G16B16A16_SFLOAT
                && sf.color_space == vk::ColorSpaceKHR::EXTENDED_SRGB_LINEAR_EXT
            {
                return (sf.format, sf.color_space);
            }
        }
        for sf in available {
            if sf.format == vk::Format::A2B10G10R10_UNORM_PACK32
                || sf.format == vk::Format::B8G8R8A8_SRGB
            {
                return (sf.format, sf.color_space);
            }
        }
    }
    for sf in available {
        if sf.format == vk::Format::B8G8R8A8_SRGB
            && sf.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
        {
            return (sf.format, sf.color_space);
        }
    }
    available
        .first()
        .map(|s| (s.format, s.color_space))
        .unwrap_or((vk::Format::B8G8R8A8_SRGB, vk::ColorSpaceKHR::SRGB_NONLINEAR))
}

/// Rank swapchain present modes prioritizing zero-latency `MAILBOX` over `FIFO_RELAXED` / `FIFO`.
pub fn select_present_mode(available: &[vk::PresentModeKHR]) -> vk::PresentModeKHR {
    if available.contains(&vk::PresentModeKHR::MAILBOX) {
        vk::PresentModeKHR::MAILBOX
    } else if available.contains(&vk::PresentModeKHR::FIFO_RELAXED) {
        vk::PresentModeKHR::FIFO_RELAXED
    } else {
        vk::PresentModeKHR::FIFO
    }
}

/// Convert little-endian SPIR-V bytes into aligned `u32` words after magic validation (`0x07230203`).
pub fn spirv_words_from_bytes(bytes: &[u8]) -> Result<Vec<u32>, String> {
    if bytes.len() < 20 || (bytes.len() & 3) != 0 {
        return Err("invalid SPIR-V byte length".to_string());
    }
    let words: Vec<u32> = bytes
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    if words.first().copied() != Some(0x0723_0203) {
        return Err("invalid SPIR-V magic word".to_string());
    }
    Ok(words)
}

#[derive(Default)]
pub struct VulkanDrawBatch {
    pub viewport_w_px: u32,
    pub viewport_h_px: u32,
    pub scale_factor: f32,
    pub solid_quads: Vec<QuadPrimitiveGpu>,
    pub undercurl_quads: Vec<QuadPrimitiveGpu>,
    pub glyph_instances: Vec<GlyphDrawInstanceGpu>,
}

impl VulkanDrawBatch {
    /// Partition an immutable `RenderFrameSnapshotView` into instanced Vulkan pipeline batches.
    pub fn build_from_snapshot(snapshot: &RenderFrameSnapshotView) -> Self {
        let mut batch = Self {
            viewport_w_px: snapshot.header.viewport_w_px,
            viewport_h_px: snapshot.header.viewport_h_px,
            scale_factor: snapshot.header.scale_factor.max(1.0),
            solid_quads: Vec::new(),
            undercurl_quads: Vec::new(),
            glyph_instances: Vec::new(),
        };
        if !snapshot.quads.ptr.is_null() && snapshot.quads.len > 0 {
            // SAFETY: Valid immutable slice backed by pinned `RenderFrameArena` retained by caller.
            let quads = unsafe {
                core::slice::from_raw_parts(snapshot.quads.ptr, snapshot.quads.len as usize)
            };
            for q in quads {
                let gpu = QuadPrimitiveGpu::from_abi(q);
                if q.kind == QuadKind::Undercurl as u32 {
                    batch.undercurl_quads.push(gpu);
                } else {
                    batch.solid_quads.push(gpu);
                }
            }
        }
        batch
    }
}

/// Vulkan 1.3 dynamic-rendering device context when `libvulkan.so.1` is loaded dynamically at runtime.
pub struct VulkanDeviceContext {
    pub _entry: ash::Entry,
    pub instance: ash::Instance,
    pub device: ash::Device,
    pub timeline_semaphore: vk::Semaphore,
    pub config: VulkanSurfaceConfig,
}

impl VulkanDeviceContext {
    /// Load Vulkan 1.3 entry dynamically via `dlopen` (zero link-time C `libvulkan` dependency).
    pub fn probe_dynamic_vulkan_1_3() -> Result<ash::Entry, String> {
        // SAFETY: `ash::Entry::load` dynamically opens platform Vulkan loader if installed.
        unsafe { ash::Entry::load() }.map_err(|e| format!("Vulkan loader unavailable: {e}"))
    }

    pub fn required_vulkan_1_3_features() -> (
        vk::PhysicalDeviceVulkan12Features<'static>,
        vk::PhysicalDeviceVulkan13Features<'static>,
    ) {
        let f12 = vk::PhysicalDeviceVulkan12Features::default().timeline_semaphore(true);
        let f13 = vk::PhysicalDeviceVulkan13Features::default().dynamic_rendering(true);
        (f12, f13)
    }

    /// Create a Vulkan `VkShaderModule` from validated SPIR-V bytes.
    pub fn create_shader_module(device: &ash::Device, spv_bytes: &[u8]) -> Result<vk::ShaderModule, String> {
        let words = spirv_words_from_bytes(spv_bytes)?;
        let info = vk::ShaderModuleCreateInfo::default().code(&words);
        // SAFETY: Valid initialized `ash::Device` and aligned SPIR-V slice `words`.
        unsafe { device.create_shader_module(&info, None) }
            .map_err(|e| format!("vkCreateShaderModule failed: {e:?}"))
    }
}

impl Drop for VulkanDeviceContext {
    fn drop(&mut self) {
        // SAFETY: Wait idle and release owned Vulkan handles in reverse creation order.
        unsafe {
            let _ = self.device.device_wait_idle();
            if self.timeline_semaphore != vk::Semaphore::null() {
                self.device.destroy_semaphore(self.timeline_semaphore, None);
            }
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use femacs_render_abi::{QuadPrimitive, SliceRef};

    #[test]
    fn vulkan_surface_format_present_mode_and_spirv_validation() {
        let hdr_avail = [
            vk::SurfaceFormatKHR {
                format: vk::Format::B8G8R8A8_SRGB,
                color_space: vk::ColorSpaceKHR::SRGB_NONLINEAR,
            },
            vk::SurfaceFormatKHR {
                format: vk::Format::R16G16B16A16_SFLOAT,
                color_space: vk::ColorSpaceKHR::EXTENDED_SRGB_LINEAR_EXT,
            },
        ];
        assert_eq!(
            select_swapchain_format(&hdr_avail, ColorSpace::ExtendedLinearDisplayP3),
            (
                vk::Format::R16G16B16A16_SFLOAT,
                vk::ColorSpaceKHR::EXTENDED_SRGB_LINEAR_EXT
            )
        );
        assert_eq!(
            select_present_mode(&[vk::PresentModeKHR::FIFO, vk::PresentModeKHR::MAILBOX]),
            vk::PresentModeKHR::MAILBOX
        );

        let mut valid_spv = Vec::new();
        for w in [0x0723_0203u32, 0x0001_0500, 0, 1, 0] {
            valid_spv.extend_from_slice(&w.to_le_bytes());
        }
        assert_eq!(spirv_words_from_bytes(&valid_spv).unwrap().len(), 5);
        assert!(spirv_words_from_bytes(&[0u8; 20]).is_err());
        assert!(spirv_words_from_bytes(&[0u8; 7]).is_err());
    }

    #[test]
    fn vulkan_draw_batch_partitions_undercurls_from_solid_quads() {
        let quads = [
            QuadPrimitive {
                kind: QuadKind::Background as u32,
                ..QuadPrimitive::default()
            },
            QuadPrimitive {
                kind: QuadKind::Undercurl as u32,
                ..QuadPrimitive::default()
            },
        ];
        let mut snap = RenderFrameSnapshotView::default();
        snap.header.viewport_w_px = 1920;
        snap.header.viewport_h_px = 1080;
        snap.header.scale_factor = 2.0;
        snap.quads = SliceRef {
            ptr: quads.as_ptr(),
            len: quads.len() as u32,
            _pad: 0,
        };
        let batch = VulkanDrawBatch::build_from_snapshot(&snap);
        assert_eq!(batch.solid_quads.len(), 1);
        assert_eq!(batch.undercurl_quads.len(), 1);
        assert_eq!((batch.viewport_w_px, batch.viewport_h_px), (1920, 1080));
    }
}
