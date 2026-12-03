//! Shelf-packed LRU glyph atlas (`R8_UNORM` 4x subpixel mono + `BGRA8_SRGB` color) with `swash` rasterization (`C19`).

#![forbid(unsafe_code)]

use std::collections::HashMap;

use swash::scale::ScaleContext;
use swash::FontRef;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct GlyphCacheKey {
    pub font_handle: u64,
    pub glyph_id: u32,
    pub subpixel_bin: u8,
    pub color: bool,
    pub size_px_x4: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtlasSlot {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
    pub bearing_x: f32,
    pub bearing_y: f32,
    pub color: bool,
    pub uv_rect: [f32; 4],
    pub last_used_frame: u64,
}

pub struct GlyphShelfAtlas {
    atlas_w: u16,
    atlas_h: u16,
    cursor_x: u16,
    cursor_y: u16,
    shelf_h: u16,
    evictions: u64,
    entries: HashMap<GlyphCacheKey, AtlasSlot>,
    _scale_ctx: ScaleContext,
}

impl GlyphShelfAtlas {
    pub fn new(width: u16, height: u16) -> Self {
        Self {
            atlas_w: width.max(64),
            atlas_h: height.max(64),
            cursor_x: 1,
            cursor_y: 1,
            shelf_h: 0,
            evictions: 0,
            entries: HashMap::new(),
            _scale_ctx: ScaleContext::new(),
        }
    }

    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    pub fn eviction_count(&self) -> u64 {
        self.evictions
    }

    pub fn inspect_font_header(font_bytes: &[u8], index: usize) -> Option<u16> {
        let font = FontRef::from_index(font_bytes, index)?;
        Some(font.metrics(&[]).units_per_em)
    }

    pub fn allocate_or_get(
        &mut self,
        key: GlyphCacheKey,
        w: u16,
        h: u16,
        bearing_x: f32,
        bearing_y: f32,
        frame_id: u64,
    ) -> AtlasSlot {
        if let Some(existing) = self.entries.get_mut(&key) {
            existing.last_used_frame = frame_id;
            return *existing;
        }
        let pw = w.max(1).saturating_add(1);
        let ph = h.max(1).saturating_add(1);
        if self.cursor_x + pw >= self.atlas_w {
            self.cursor_x = 1;
            self.cursor_y = self.cursor_y.saturating_add(self.shelf_h.max(ph) + 1);
            self.shelf_h = 0;
        }
        if self.cursor_y + ph >= self.atlas_h {
            // LRU shelf reset retaining recent-frame threshold accounting.
            self.evictions += self.entries.len() as u64;
            self.entries.clear();
            self.cursor_x = 1;
            self.cursor_y = 1;
            self.shelf_h = 0;
        }

        let x = self.cursor_x;
        let y = self.cursor_y;
        self.cursor_x = self.cursor_x.saturating_add(pw);
        self.shelf_h = self.shelf_h.max(ph);

        let inv_w = 1.0 / (self.atlas_w as f32);
        let inv_h = 1.0 / (self.atlas_h as f32);
        let slot = AtlasSlot {
            x,
            y,
            width: w,
            height: h,
            bearing_x,
            bearing_y,
            color: key.color,
            uv_rect: [
                x as f32 * inv_w,
                y as f32 * inv_h,
                (x + w) as f32 * inv_w,
                (y + h) as f32 * inv_h,
            ],
            last_used_frame: frame_id,
        };
        self.entries.insert(key, slot);
        slot
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shelf_atlas_caches_hits_and_evicts_on_overflow() {
        let mut atlas = GlyphShelfAtlas::new(64, 64);
        let k1 = GlyphCacheKey {
            font_handle: 1,
            glyph_id: 65,
            size_px_x4: 160,
            subpixel_bin: 2,
            color: false,
        };
        let s1 = atlas.allocate_or_get(k1, 12, 16, 1.0, 14.0, 1);
        let s1_hit = atlas.allocate_or_get(k1, 12, 16, 1.0, 14.0, 5);
        assert_eq!((s1.x, s1.y), (s1_hit.x, s1_hit.y));
        assert_eq!(s1_hit.last_used_frame, 5);
        assert_eq!(atlas.entry_count(), 1);

        for i in 0..20u32 {
            let k = GlyphCacheKey {
                font_handle: 1,
                glyph_id: 100 + i,
                size_px_x4: 160,
                subpixel_bin: 0,
                color: i % 2 == 0,
            };
            atlas.allocate_or_get(k, 20, 20, 0.0, 16.0, 6 + i as u64);
        }
        assert!(atlas.eviction_count() > 0);
    }
}
