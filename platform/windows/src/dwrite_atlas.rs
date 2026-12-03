//! DirectWrite ClearType 4x subpixel & COLRv1 color glyph atlas (`C20`).

#![deny(static_mut_refs, unsafe_op_in_unsafe_fn)]

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct DWriteGlyphKey {
    pub font_id: u64,
    pub glyph_index: u16,
    pub subpixel_x4: u8,
    pub colrv1: bool,
    pub em_size_x4: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DWriteAtlasRect {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
    pub uv: [f32; 4],
    pub colrv1: bool,
}

pub struct DirectWriteAtlas {
    width: u16,
    height: u16,
    cx: u16,
    cy: u16,
    shelf_h: u16,
    slots: HashMap<DWriteGlyphKey, DWriteAtlasRect>,
}

impl DirectWriteAtlas {
    pub fn new(width: u16, height: u16) -> Self {
        Self {
            width: width.max(64),
            height: height.max(64),
            cx: 1,
            cy: 1,
            shelf_h: 0,
            slots: HashMap::new(),
        }
    }

    pub fn insert_or_get(&mut self, key: DWriteGlyphKey, w: u16, h: u16) -> DWriteAtlasRect {
        if let Some(&hit) = self.slots.get(&key) {
            return hit;
        }
        let pw = w.max(1).saturating_add(1);
        let ph = h.max(1).saturating_add(1);
        if self.cx + pw >= self.width {
            self.cx = 1;
            self.cy = self.cy.saturating_add(self.shelf_h.max(ph) + 1);
            self.shelf_h = 0;
        }
        if self.cy + ph >= self.height {
            self.slots.clear();
            self.cx = 1;
            self.cy = 1;
            self.shelf_h = 0;
        }
        let x = self.cx;
        let y = self.cy;
        self.cx = self.cx.saturating_add(pw);
        self.shelf_h = self.shelf_h.max(ph);
        let iw = 1.0 / self.width as f32;
        let ih = 1.0 / self.height as f32;
        let rect = DWriteAtlasRect {
            x,
            y,
            w,
            h,
            uv: [x as f32 * iw, y as f32 * ih, (x + w) as f32 * iw, (y + h) as f32 * ih],
            colrv1: key.colrv1,
        };
        self.slots.insert(key, rect);
        rect
    }
}

#[cfg(windows)]
pub fn create_dwrite_factory() -> windows::core::Result<windows::Win32::Graphics::DirectWrite::IDWriteFactory5> {
    use windows::Win32::Graphics::DirectWrite::{
        DWriteCreateFactory, IDWriteFactory5, DWRITE_FACTORY_TYPE_SHARED,
    };
    // SAFETY: `DWriteCreateFactory` initializes a shared stateless COM DirectWrite factory.
    unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dwrite_atlas_separates_subpixel_and_colrv1_keys() {
        let mut atlas = DirectWriteAtlas::new(128, 128);
        let k_mono = DWriteGlyphKey {
            font_id: 7,
            glyph_index: 42,
            subpixel_x4: 0,
            colrv1: false,
            em_size_x4: 64,
        };
        let k_sub = DWriteGlyphKey {
            subpixel_x4: 2,
            ..k_mono
        };
        let k_colr = DWriteGlyphKey {
            colrv1: true,
            ..k_mono
        };
        let r1 = atlas.insert_or_get(k_mono, 10, 14);
        let r2 = atlas.insert_or_get(k_sub, 10, 14);
        let r3 = atlas.insert_or_get(k_colr, 18, 18);
        assert_ne!((r1.x, r1.y), (r2.x, r2.y));
        assert!(!r1.colrv1);
        assert!(r3.colrv1);
        assert_eq!(atlas.insert_or_get(k_mono, 10, 14), r1);
    }
}
