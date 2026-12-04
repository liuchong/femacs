//! Safe double-buffered immutable display list snapshots and timing telemetry.

#![forbid(unsafe_code)]

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, OnceLock};

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorSpace {
    Srgb = 0,
    DisplayP3 = 1,
    ExtendedLinearDisplayP3 = 2,
    Hdr10Pq = 3,
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuadKind {
    Background = 0,
    Selection = 1,
    Border = 2,
    Cursor = 3,
    Underline = 4,
    Undercurl = 5,
    Strikethrough = 6,
    Image = 7,
    FringeBitmap = 8,
    Divider = 9,
    BoxRelief = 10,
    ClearArea = 11,
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderCommandKind {
    ClearFull = 0,
    Scroll = 1,
    Quad = 2,
    GlyphRun = 3,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RenderCommand {
    pub kind: u32,
    pub index: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SliceRef<T> {
    pub ptr: *const T,
    pub len: u32,
    pub _pad: u32,
}

// SAFETY-NOTE: SliceRef points into pinned heap storage owned by an Arc<RenderFrameArena>
// whose drop is deferred until after native GPU snapshot release.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameHeader {
    pub frame_id: u64,
    pub generation: u64,
    pub viewport_w_px: u32,
    pub viewport_h_px: u32,
    pub scale_factor: f32,
    pub edr_headroom: f32,
    pub color_space: u32,
    pub clear_full: u32,
    pub background_rgba: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DamageRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollOp {
    pub src_x: f32,
    pub src_y: f32,
    pub w: f32,
    pub h: f32,
    pub dst_x: f32,
    pub dst_y: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindowSurface {
    pub window_id: u64,
    pub clip_x: f32,
    pub clip_y: f32,
    pub clip_w: f32,
    pub clip_h: f32,
    pub scroll_offset_px: f32,
    pub flags: u32,
}

#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct QuadPrimitive {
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

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GlyphInstance {
    pub glyph_id: u32,
    pub flags: u32,
    pub pos_x: f32,
    pub pos_y: f32,
    pub advance_x: f32,
    pub subpixel_bin: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GlyphRun {
    pub font_handle: u64,
    pub font_size_px: f32,
    pub scale_factor: f32,
    pub rgba: [f32; 4],
    pub clip_x: f32,
    pub clip_y: f32,
    pub clip_w: f32,
    pub clip_h: f32,
    pub flags: u32,
    pub glyph_offset: u32,
    pub glyph_count: u32,
    pub _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ChromeStateView {
    pub title_ptr: *const u8,
    pub title_len: u32,
    pub _pad0: u32,
    pub echo_ptr: *const u8,
    pub echo_len: u32,
    pub dirty: u32,
    pub alpha: f32,
    pub dark_mode: u32,
    pub tab_count: u32,
    pub _pad1: u32,
}

impl Default for ChromeStateView {
    fn default() -> Self {
        Self {
            title_ptr: core::ptr::null(),
            title_len: 0,
            _pad0: 0,
            echo_ptr: core::ptr::null(),
            echo_len: 0,
            dirty: 0,
            alpha: 1.0,
            dark_mode: 1,
            tab_count: 1,
            _pad1: 0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ImeCandidateRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub valid: u32,
    pub _pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameTimingStats {
    pub sample_count: u64,
    pub last_cpu_ns: u64,
    pub last_gpu_ns: u64,
    pub p50_ns: u64,
    pub p95_ns: u64,
    pub p99_ns: u64,
    pub max_ns: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct RenderFrameSnapshotView {
    pub arena_handle: *const std::ffi::c_void,
    pub header: FrameHeader,
    pub damages: SliceRef<DamageRect>,
    pub scrolls: SliceRef<ScrollOp>,
    pub windows: SliceRef<WindowSurface>,
    pub quads: SliceRef<QuadPrimitive>,
    pub glyph_runs: SliceRef<GlyphRun>,
    pub glyphs: SliceRef<GlyphInstance>,
    pub chrome: ChromeStateView,
    pub ime_cursor: ImeCandidateRect,
    pub commands: SliceRef<RenderCommand>,
}

impl Default for RenderFrameSnapshotView {
    fn default() -> Self {
        Self {
            arena_handle: core::ptr::null(),
            header: FrameHeader::default(),
            damages: SliceRef {
                ptr: core::ptr::null(),
                len: 0,
                _pad: 0,
            },
            scrolls: SliceRef {
                ptr: core::ptr::null(),
                len: 0,
                _pad: 0,
            },
            windows: SliceRef {
                ptr: core::ptr::null(),
                len: 0,
                _pad: 0,
            },
            quads: SliceRef {
                ptr: core::ptr::null(),
                len: 0,
                _pad: 0,
            },
            glyph_runs: SliceRef {
                ptr: core::ptr::null(),
                len: 0,
                _pad: 0,
            },
            glyphs: SliceRef {
                ptr: core::ptr::null(),
                len: 0,
                _pad: 0,
            },
            chrome: ChromeStateView::default(),
            ime_cursor: ImeCandidateRect::default(),
            commands: SliceRef {
                ptr: core::ptr::null(),
                len: 0,
                _pad: 0,
            },
        }
    }
}

/// Owned immutable snapshot arena backing all slice pointers inside a
/// [`RenderFrameSnapshotView`].
#[derive(Debug)]
pub struct RenderFrameArena {
    pub header: FrameHeader,
    pub damages: Box<[DamageRect]>,
    pub scrolls: Box<[ScrollOp]>,
    pub windows: Box<[WindowSurface]>,
    pub quads: Box<[QuadPrimitive]>,
    pub glyph_runs: Box<[GlyphRun]>,
    pub glyphs: Box<[GlyphInstance]>,
    pub commands: Box<[RenderCommand]>,
    pub title: Box<[u8]>,
    pub echo: Box<[u8]>,
    pub dirty: u32,
    pub alpha: f32,
    pub dark_mode: u32,
    pub tab_count: u32,
    pub ime_cursor: ImeCandidateRect,
}

impl RenderFrameArena {
    pub fn view(self: &Arc<Self>) -> RenderFrameSnapshotView {
        let raw_arena = Arc::as_ptr(self) as *const std::ffi::c_void;
        RenderFrameSnapshotView {
            arena_handle: raw_arena,
            header: self.header,
            damages: SliceRef {
                ptr: self.damages.as_ptr(),
                len: u32::try_from(self.damages.len()).unwrap_or(u32::MAX),
                _pad: 0,
            },
            scrolls: SliceRef {
                ptr: self.scrolls.as_ptr(),
                len: u32::try_from(self.scrolls.len()).unwrap_or(u32::MAX),
                _pad: 0,
            },
            windows: SliceRef {
                ptr: self.windows.as_ptr(),
                len: u32::try_from(self.windows.len()).unwrap_or(u32::MAX),
                _pad: 0,
            },
            quads: SliceRef {
                ptr: self.quads.as_ptr(),
                len: u32::try_from(self.quads.len()).unwrap_or(u32::MAX),
                _pad: 0,
            },
            glyph_runs: SliceRef {
                ptr: self.glyph_runs.as_ptr(),
                len: u32::try_from(self.glyph_runs.len()).unwrap_or(u32::MAX),
                _pad: 0,
            },
            glyphs: SliceRef {
                ptr: self.glyphs.as_ptr(),
                len: u32::try_from(self.glyphs.len()).unwrap_or(u32::MAX),
                _pad: 0,
            },
            chrome: ChromeStateView {
                title_ptr: self.title.as_ptr(),
                title_len: u32::try_from(self.title.len()).unwrap_or(u32::MAX),
                _pad0: 0,
                echo_ptr: self.echo.as_ptr(),
                echo_len: u32::try_from(self.echo.len()).unwrap_or(u32::MAX),
                dirty: self.dirty,
                alpha: self.alpha,
                dark_mode: self.dark_mode,
                tab_count: self.tab_count,
                _pad1: 0,
            },
            ime_cursor: self.ime_cursor,
            commands: SliceRef {
                ptr: self.commands.as_ptr(),
                len: u32::try_from(self.commands.len()).unwrap_or(u32::MAX),
                _pad: 0,
            },
        }
    }
}

#[derive(Default)]
struct StagingFrame {
    active: bool,
    viewport_w_px: u32,
    viewport_h_px: u32,
    scale_factor: f32,
    edr_headroom: f32,
    color_space: u32,
    clear_full: bool,
    background_rgba: [f32; 4],
    damages: Vec<DamageRect>,
    scrolls: Vec<ScrollOp>,
    windows: Vec<WindowSurface>,
    quads: Vec<QuadPrimitive>,
    glyph_runs: Vec<GlyphRun>,
    glyphs: Vec<GlyphInstance>,
    commands: Vec<RenderCommand>,
}

impl StagingFrame {
    fn reset_keep_viewport(&mut self) {
        self.clear_full = false;
        self.damages.clear();
        self.scrolls.clear();
        self.windows.clear();
        self.quads.clear();
        self.glyph_runs.clear();
        self.glyphs.clear();
        self.commands.clear();
    }

    fn has_content(&self) -> bool {
        self.clear_full
            || !self.damages.is_empty()
            || !self.scrolls.is_empty()
            || !self.quads.is_empty()
            || !self.glyph_runs.is_empty()
            || !self.commands.is_empty()
    }
}

struct FrameChannel {
    next_generation: u64,
    staging: StagingFrame,
    latest: Option<Arc<RenderFrameArena>>,
    pending_deltas: VecDeque<Arc<RenderFrameArena>>,
    title: String,
    echo: String,
    dirty: bool,
    alpha: f32,
    dark_mode: bool,
    tab_count: u32,
    ime_cursor: ImeCandidateRect,
    timings_ns: VecDeque<(u64, u64)>,
}

impl Default for FrameChannel {
    fn default() -> Self {
        Self {
            next_generation: 1,
            staging: StagingFrame {
                scale_factor: 2.0,
                edr_headroom: 1.0,
                color_space: ColorSpace::ExtendedLinearDisplayP3 as u32,
                background_rgba: [0.0, 0.0, 0.0, 1.0],
                ..StagingFrame::default()
            },
            latest: None,
            pending_deltas: VecDeque::with_capacity(64),
            title: String::new(),
            echo: String::new(),
            dirty: false,
            alpha: 1.0,
            dark_mode: true,
            tab_count: 1,
            ime_cursor: ImeCandidateRect::default(),
            timings_ns: VecDeque::with_capacity(512),
        }
    }
}

impl FrameChannel {
    fn ensure_staging_active(&mut self) {
        if !self.staging.active {
            self.staging.active = true;
            self.staging.reset_keep_viewport();
        }
    }

    fn commit(&mut self, frame_id: u64) -> Option<u64> {
        if !self.staging.active && !self.staging.has_content() {
            return None;
        }
        self.staging.active = false;
        if !self.staging.has_content() {
            return None;
        }

        let generation = self.next_generation;
        self.next_generation = self.next_generation.saturating_add(1);

        let header = FrameHeader {
            frame_id,
            generation,
            viewport_w_px: self.staging.viewport_w_px,
            viewport_h_px: self.staging.viewport_h_px,
            scale_factor: if self.staging.scale_factor > 0.0 {
                self.staging.scale_factor
            } else {
                2.0
            },
            edr_headroom: self.staging.edr_headroom.max(1.0),
            color_space: self.staging.color_space,
            clear_full: u32::from(self.staging.clear_full),
            background_rgba: self.staging.background_rgba,
        };

        let arena = Arc::new(RenderFrameArena {
            header,
            damages: self.staging.damages.split_off(0).into_boxed_slice(),
            scrolls: self.staging.scrolls.split_off(0).into_boxed_slice(),
            windows: self.staging.windows.split_off(0).into_boxed_slice(),
            quads: self.staging.quads.split_off(0).into_boxed_slice(),
            glyph_runs: self.staging.glyph_runs.split_off(0).into_boxed_slice(),
            glyphs: self.staging.glyphs.split_off(0).into_boxed_slice(),
            commands: self.staging.commands.split_off(0).into_boxed_slice(),
            title: self.title.as_bytes().to_vec().into_boxed_slice(),
            echo: self.echo.as_bytes().to_vec().into_boxed_slice(),
            dirty: u32::from(self.dirty),
            alpha: self.alpha,
            dark_mode: u32::from(self.dark_mode),
            tab_count: self.tab_count,
            ime_cursor: self.ime_cursor,
        });

        self.staging.clear_full = false;
        self.latest = Some(Arc::clone(&arena));

        // Bound queued intermediate deltas to avoid unbounded growth if a display is sleeping;
        // if saturated, preserve any clear_full flag and keep the newest deltas.
        if self.pending_deltas.len() >= 128 {
            self.pending_deltas.pop_front();
        }
        self.pending_deltas.push_back(arena);
        Some(generation)
    }

    fn stats(&self) -> FrameTimingStats {
        if self.timings_ns.is_empty() {
            return FrameTimingStats::default();
        }
        let mut totals: Vec<u64> = self
            .timings_ns
            .iter()
            .map(|(cpu, gpu)| (*cpu).max(*gpu))
            .collect();
        totals.sort_unstable();
        let n = totals.len();
        let pct = |num: usize, den: usize| -> u64 {
            let idx = ((n.saturating_sub(1)) * num) / den;
            totals[idx]
        };
        let &(last_cpu_ns, last_gpu_ns) = self.timings_ns.back().unwrap_or(&(0, 0));
        FrameTimingStats {
            sample_count: n as u64,
            last_cpu_ns,
            last_gpu_ns,
            p50_ns: pct(50, 100),
            p95_ns: pct(95, 100),
            p99_ns: pct(99, 100),
            max_ns: *totals.last().unwrap_or(&0),
        }
    }
}

#[derive(Default)]
pub struct RenderStore {
    channels: Mutex<HashMap<u64, FrameChannel>>,
}

static STORE: OnceLock<RenderStore> = OnceLock::new();

pub fn global_store() -> &'static RenderStore {
    STORE.get_or_init(RenderStore::default)
}

impl RenderStore {
    pub fn begin_frame(
        &self,
        frame_id: u64,
        viewport_w_px: u32,
        viewport_h_px: u32,
        scale_factor: f32,
        edr_headroom: f32,
        color_space: u32,
    ) {
        let Ok(mut map) = self.channels.lock() else {
            return;
        };
        let ch = map.entry(frame_id).or_default();
        if !ch.staging.active {
            ch.staging.active = true;
            ch.staging.reset_keep_viewport();
        }
        if viewport_w_px > 0 {
            ch.staging.viewport_w_px = viewport_w_px;
        }
        if viewport_h_px > 0 {
            ch.staging.viewport_h_px = viewport_h_px;
        }
        if scale_factor > 0.0 {
            ch.staging.scale_factor = scale_factor;
        }
        if edr_headroom > 0.0 {
            ch.staging.edr_headroom = edr_headroom;
        }
        ch.staging.color_space = color_space;
    }

    pub fn clear_frame(&self, frame_id: u64, background_rgba: [f32; 4]) {
        let Ok(mut map) = self.channels.lock() else {
            return;
        };
        let ch = map.entry(frame_id).or_default();
        ch.ensure_staging_active();
        ch.staging.reset_keep_viewport();
        ch.staging.clear_full = true;
        ch.staging.background_rgba = background_rgba;
        ch.staging.commands.push(RenderCommand {
            kind: RenderCommandKind::ClearFull as u32,
            index: 0,
        });
    }

    pub fn clear_area(
        &self,
        frame_id: u64,
        quad: QuadPrimitive,
    ) {
        let Ok(mut map) = self.channels.lock() else {
            return;
        };
        let ch = map.entry(frame_id).or_default();
        ch.ensure_staging_active();
        let idx = u32::try_from(ch.staging.quads.len()).unwrap_or(u32::MAX);
        ch.staging.quads.push(quad);
        ch.staging.commands.push(RenderCommand {
            kind: RenderCommandKind::Quad as u32,
            index: idx,
        });
        ch.staging.damages.push(DamageRect {
            x: quad.x,
            y: quad.y,
            w: quad.w,
            h: quad.h,
            flags: 0,
        });
    }

    pub fn push_scroll(&self, frame_id: u64, scroll: ScrollOp) {
        let Ok(mut map) = self.channels.lock() else {
            return;
        };
        let ch = map.entry(frame_id).or_default();
        ch.ensure_staging_active();
        let idx = u32::try_from(ch.staging.scrolls.len()).unwrap_or(u32::MAX);
        ch.staging.scrolls.push(scroll);
        ch.staging.commands.push(RenderCommand {
            kind: RenderCommandKind::Scroll as u32,
            index: idx,
        });
        ch.staging.damages.push(DamageRect {
            x: scroll.dst_x,
            y: scroll.dst_y,
            w: scroll.w,
            h: scroll.h,
            flags: 1,
        });
    }

    pub fn push_damage(&self, frame_id: u64, damage: DamageRect) {
        let Ok(mut map) = self.channels.lock() else {
            return;
        };
        let ch = map.entry(frame_id).or_default();
        ch.ensure_staging_active();
        ch.staging.damages.push(damage);
    }

    pub fn push_window(&self, frame_id: u64, window: WindowSurface) {
        let Ok(mut map) = self.channels.lock() else {
            return;
        };
        let ch = map.entry(frame_id).or_default();
        ch.ensure_staging_active();
        ch.staging.windows.push(window);
    }

    pub fn push_quad(&self, frame_id: u64, quad: QuadPrimitive) {
        let Ok(mut map) = self.channels.lock() else {
            return;
        };
        let ch = map.entry(frame_id).or_default();
        ch.ensure_staging_active();
        let idx = u32::try_from(ch.staging.quads.len()).unwrap_or(u32::MAX);
        ch.staging.quads.push(quad);
        ch.staging.commands.push(RenderCommand {
            kind: RenderCommandKind::Quad as u32,
            index: idx,
        });
    }

    pub fn push_glyph_run(
        &self,
        frame_id: u64,
        mut run: GlyphRun,
        instances: &[GlyphInstance],
    ) {
        if instances.is_empty() {
            return;
        }
        let Ok(mut map) = self.channels.lock() else {
            return;
        };
        let ch = map.entry(frame_id).or_default();
        ch.ensure_staging_active();
        let run_idx = u32::try_from(ch.staging.glyph_runs.len()).unwrap_or(u32::MAX);
        let offset = u32::try_from(ch.staging.glyphs.len()).unwrap_or(u32::MAX);
        let count = u32::try_from(instances.len()).unwrap_or(u32::MAX);
        run.glyph_offset = offset;
        run.glyph_count = count;
        ch.staging.glyphs.extend_from_slice(instances);
        ch.staging.glyph_runs.push(run);
        ch.staging.commands.push(RenderCommand {
            kind: RenderCommandKind::GlyphRun as u32,
            index: run_idx,
        });
    }

    pub fn set_chrome(
        &self,
        frame_id: u64,
        title: Option<&str>,
        echo: Option<&str>,
        dirty: bool,
        alpha: f32,
        dark_mode: bool,
        tab_count: u32,
    ) {
        let Ok(mut map) = self.channels.lock() else {
            return;
        };
        let ch = map.entry(frame_id).or_default();
        if let Some(t) = title {
            ch.title.clear();
            ch.title.push_str(t);
        }
        if let Some(e) = echo {
            ch.echo.clear();
            ch.echo.push_str(e);
        }
        ch.dirty = dirty;
        if alpha.is_finite() && alpha > 0.0 {
            ch.alpha = alpha;
        }
        ch.dark_mode = dark_mode;
        ch.tab_count = tab_count.max(1);
    }

    pub fn set_ime_cursor_rect(&self, frame_id: u64, rect: ImeCandidateRect) {
        let Ok(mut map) = self.channels.lock() else {
            return;
        };
        let ch = map.entry(frame_id).or_default();
        ch.ime_cursor = rect;
    }

    pub fn ime_cursor_rect(&self, frame_id: u64) -> Option<ImeCandidateRect> {
        let Ok(map) = self.channels.lock() else {
            return None;
        };
        map.get(&frame_id)
            .map(|ch| ch.ime_cursor)
            .filter(|r| r.valid != 0)
    }

    pub fn commit_frame(&self, frame_id: u64) -> Option<u64> {
        let Ok(mut map) = self.channels.lock() else {
            return None;
        };
        map.get_mut(&frame_id)?.commit(frame_id)
    }

    pub fn drain_next_snapshot(&self, frame_id: u64) -> Option<Arc<RenderFrameArena>> {
        let Ok(mut map) = self.channels.lock() else {
            return None;
        };
        map.get_mut(&frame_id)?.pending_deltas.pop_front()
    }

    pub fn latest_snapshot(&self, frame_id: u64) -> Option<Arc<RenderFrameArena>> {
        let Ok(map) = self.channels.lock() else {
            return None;
        };
        map.get(&frame_id)?.latest.as_ref().map(Arc::clone)
    }

    pub fn record_frame_timing(&self, frame_id: u64, cpu_ns: u64, gpu_ns: u64) {
        let Ok(mut map) = self.channels.lock() else {
            return;
        };
        let ch = map.entry(frame_id).or_default();
        if ch.timings_ns.len() >= 512 {
            ch.timings_ns.pop_front();
        }
        ch.timings_ns.push_back((cpu_ns, gpu_ns));
    }

    pub fn frame_stats(&self, frame_id: u64) -> FrameTimingStats {
        let Ok(map) = self.channels.lock() else {
            return FrameTimingStats::default();
        };
        map.get(&frame_id)
            .map(FrameChannel::stats)
            .unwrap_or_default()
    }

    pub fn destroy_frame(&self, frame_id: u64) {
        if let Ok(mut map) = self.channels.lock() {
            map.remove(&frame_id);
        }
    }
}

const _: () = assert!(core::mem::size_of::<QuadPrimitive>() == 80);
const _: () = assert!(core::mem::align_of::<QuadPrimitive>() == 16);
const _: () = assert!(core::mem::size_of::<GlyphRun>() == 64);
const _: () = assert!(core::mem::size_of::<GlyphInstance>() == 24);
const _: () = assert!(core::mem::size_of::<ChromeStateView>() == 48);
const _: () = assert!(core::mem::size_of::<ImeCandidateRect>() == 24);
const _: () = assert!(core::mem::size_of::<RenderFrameSnapshotView>() == 248);
const _: () = assert!(core::mem::size_of::<RenderCommand>() == 8);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abi_struct_layouts_match_metal_and_swift() {
        assert_eq!(core::mem::size_of::<QuadPrimitive>(), 80);
        assert_eq!(core::mem::align_of::<QuadPrimitive>(), 16);
        assert_eq!(core::mem::offset_of!(QuadPrimitive, rgba), 0);
        assert_eq!(core::mem::offset_of!(QuadPrimitive, x), 16);
        assert_eq!(core::mem::offset_of!(QuadPrimitive, clip_x), 32);
        assert_eq!(core::mem::offset_of!(QuadPrimitive, corner_radius), 48);
        assert_eq!(core::mem::offset_of!(QuadPrimitive, resource_id), 64);
        assert_eq!(core::mem::offset_of!(QuadPrimitive, kind), 72);
        assert_eq!(core::mem::offset_of!(QuadPrimitive, flags), 76);

        assert_eq!(core::mem::size_of::<GlyphRun>(), 64);
        assert_eq!(core::mem::size_of::<GlyphInstance>(), 24);
        assert_eq!(core::mem::size_of::<ChromeStateView>(), 48);
        assert_eq!(core::mem::size_of::<ImeCandidateRect>(), 24);
        assert_eq!(core::mem::size_of::<RenderCommand>(), 8);
        assert_eq!(core::mem::size_of::<RenderFrameSnapshotView>(), 248);
    }

    #[test]
    fn render_store_generation_is_monotonic_and_drains_fifo() {
        let store = RenderStore::default();
        let fid = 42u64;

        for i in 1..=3u64 {
            store.begin_frame(fid, 800, 600, 2.0, 4.0, ColorSpace::ExtendedLinearDisplayP3 as u32);
            store.push_quad(
                fid,
                QuadPrimitive {
                    rgba: [0.1 * i as f32, 0.2, 0.3, 1.0],
                    x: i as f32 * 10.0,
                    kind: QuadKind::Background as u32,
                    ..QuadPrimitive::default()
                },
            );
            let gen_id = store.commit_frame(fid).expect("commit must produce generation");
            assert_eq!(gen_id, i);
        }

        let mut seen = Vec::new();
        while let Some(arena) = store.drain_next_snapshot(fid) {
            seen.push(arena.header.generation);
            assert_eq!(arena.quads.len(), 1);
            assert_eq!(arena.commands.len(), 1);
        }
        assert_eq!(seen, vec![1, 2, 3]);
        assert!(store.drain_next_snapshot(fid).is_none());
        assert_eq!(store.latest_snapshot(fid).unwrap().header.generation, 3);
        store.destroy_frame(fid);
        assert!(store.latest_snapshot(fid).is_none());
    }

    #[test]
    fn render_commands_preserve_painters_order_and_nested_begin_frame() {
        let store = RenderStore::default();
        let fid = 77u64;
        store.begin_frame(fid, 1000, 800, 2.0, 2.0, ColorSpace::ExtendedLinearDisplayP3 as u32);
        store.clear_frame(fid, [1.0, 1.0, 1.0, 1.0]);
        // Nested begin_frame (e.g., update_window_frame inside expose) must keep pending ClearFull.
        store.begin_frame(fid, 1000, 800, 2.0, 2.0, ColorSpace::ExtendedLinearDisplayP3 as u32);
        store.push_quad(
            fid,
            QuadPrimitive {
                kind: QuadKind::Background as u32,
                ..QuadPrimitive::default()
            },
        );
        store.push_scroll(
            fid,
            ScrollOp {
                src_x: 0.0,
                src_y: 20.0,
                w: 800.0,
                h: 400.0,
                dst_x: 0.0,
                dst_y: 0.0,
            },
        );
        store.push_glyph_run(
            fid,
            GlyphRun::default(),
            &[GlyphInstance {
                glyph_id: 65,
                ..GlyphInstance::default()
            }],
        );
        store.push_quad(
            fid,
            QuadPrimitive {
                kind: QuadKind::Cursor as u32,
                ..QuadPrimitive::default()
            },
        );

        let gen_id = store.commit_frame(fid).unwrap();
        assert_eq!(gen_id, 1);
        let snap = store.drain_next_snapshot(fid).unwrap();
        assert_eq!(snap.header.clear_full, 1);
        assert_eq!(
            snap.commands.as_ref(),
            &[
                RenderCommand {
                    kind: RenderCommandKind::ClearFull as u32,
                    index: 0,
                },
                RenderCommand {
                    kind: RenderCommandKind::Quad as u32,
                    index: 0,
                },
                RenderCommand {
                    kind: RenderCommandKind::Scroll as u32,
                    index: 0,
                },
                RenderCommand {
                    kind: RenderCommandKind::GlyphRun as u32,
                    index: 0,
                },
                RenderCommand {
                    kind: RenderCommandKind::Quad as u32,
                    index: 1,
                },
            ]
        );
        store.destroy_frame(fid);
    }

    #[test]
    fn frame_timing_percentiles_and_bounded_history() {
        let store = RenderStore::default();
        let fid = 99u64;
        for ms in (1..=100u64).rev() {
            store.record_frame_timing(fid, ms * 100_000, ms * 50_000);
        }
        let stats = store.frame_stats(fid);
        assert_eq!(stats.sample_count, 100);
        assert_eq!(stats.max_ns, 10_000_000);
        assert!(stats.p50_ns >= 4_900_000 && stats.p50_ns <= 5_100_000);
        assert!(stats.p95_ns >= 9_400_000 && stats.p95_ns <= 9_600_000);
        assert!(stats.p99_ns >= 9_800_000 && stats.p99_ns <= 10_000_000);
        store.destroy_frame(fid);
    }
}
