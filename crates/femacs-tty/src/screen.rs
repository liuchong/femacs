//! Double-buffered TTY differential cell grid with DEC 2026 synchronized flushing (`C22`).

#![forbid(unsafe_code)]

use std::fmt::Write as _;

use femacs_render_abi::{QuadKind, QuadPrimitive};

use crate::protocol::{
    write_sgr_bg_rgb, write_sgr_fg_rgb, write_sgr_reset, write_sgr_underline_color_rgb,
    write_sgr_underline_style, UnderlineStyle, DEC_SYNC_BEGIN, DEC_SYNC_END,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TtyCell {
    pub ch: char,
    pub fg: Option<[u8; 3]>,
    pub bg: Option<[u8; 3]>,
    pub underline: UnderlineStyle,
    pub underline_color: Option<[u8; 3]>,
    pub bold: bool,
    pub italic: bool,
}

impl Default for TtyCell {
    fn default() -> Self {
        Self {
            ch: ' ',
            fg: None,
            bg: None,
            underline: UnderlineStyle::None,
            underline_color: None,
            bold: false,
            italic: false,
        }
    }
}

pub struct TtyScreen {
    cols: usize,
    rows: usize,
    front: Vec<TtyCell>,
    back: Vec<TtyCell>,
}

impl TtyScreen {
    pub fn new(cols: usize, rows: usize) -> Self {
        let len = cols.max(1) * rows.max(1);
        Self {
            cols: cols.max(1),
            rows: rows.max(1),
            front: vec![TtyCell::default(); len],
            back: vec![TtyCell::default(); len],
        }
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn resize(&mut self, cols: usize, rows: usize) {
        self.cols = cols.max(1);
        self.rows = rows.max(1);
        let len = self.cols * self.rows;
        self.front.resize(len, TtyCell::default());
        self.front.fill(TtyCell::default());
        self.back.resize(len, TtyCell::default());
        self.back.fill(TtyCell::default());
    }

    pub fn set_cell(&mut self, row: usize, col: usize, cell: TtyCell) {
        if row < self.rows && col < self.cols {
            self.back[row * self.cols + col] = cell;
        }
    }

    pub fn cell_mut(&mut self, row: usize, col: usize) -> Option<&mut TtyCell> {
        if row < self.rows && col < self.cols {
            Some(&mut self.back[row * self.cols + col])
        } else {
            None
        }
    }

    /// Project shared `QuadPrimitive` decorations (`Background`/`Undercurl`) onto grid cells.
    pub fn project_quads_and_undercurls(
        &mut self,
        cell_w_px: f32,
        cell_h_px: f32,
        quads: &[QuadPrimitive],
    ) {
        let cw = cell_w_px.max(1.0);
        let ch = cell_h_px.max(1.0);
        for q in quads {
            let x0 = ((q.x / cw).floor() as isize).clamp(0, self.cols as isize) as usize;
            let x1 = (((q.x + q.w) / cw).ceil() as isize).clamp(0, self.cols as isize) as usize;
            let y0 = ((q.y / ch).floor() as isize).clamp(0, self.rows as isize) as usize;
            let y1 = (((q.y + q.h) / ch).ceil() as isize).clamp(0, self.rows as isize) as usize;
            let rgb = [
                (q.rgba[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                (q.rgba[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                (q.rgba[2].clamp(0.0, 1.0) * 255.0).round() as u8,
            ];
            for row in y0..y1 {
                for col in x0..x1 {
                    let cell = &mut self.back[row * self.cols + col];
                    if q.kind == QuadKind::Undercurl as u32 {
                        cell.underline = UnderlineStyle::Curly;
                        cell.underline_color = Some(rgb);
                    } else if q.kind == QuadKind::Background as u32 {
                        cell.bg = Some(rgb);
                    }
                }
            }
        }
    }

    /// Emit differential DEC 2026 synchronized ANSI updates and swap `back` -> `front`.
    pub fn render_diff(&mut self, out: &mut Vec<u8>) -> usize {
        let mut dirty = 0usize;
        let mut body = Vec::with_capacity(512);
        let mut cur_fg: Option<[u8; 3]> = None;
        let mut cur_bg: Option<[u8; 3]> = None;
        let mut cur_ul = UnderlineStyle::None;
        let mut cur_ul_color: Option<[u8; 3]> = None;
        let mut cur_bold = false;
        let mut cur_italic = false;
        let mut last_cursor: Option<(usize, usize)> = None;

        for r in 0..self.rows {
            for c in 0..self.cols {
                let idx = r * self.cols + c;
                if self.back[idx] == self.front[idx] {
                    continue;
                }
                dirty += 1;
                if last_cursor != Some((r, c)) {
                    let mut cup = String::new();
                    let _ = write!(&mut cup, "\x1b[{};{}H", r + 1, c + 1);
                    body.extend_from_slice(cup.as_bytes());
                }
                let cell = &self.back[idx];
                if cell.bold != cur_bold
                    || cell.italic != cur_italic
                    || cell.fg != cur_fg
                    || cell.bg != cur_bg
                    || cell.underline != cur_ul
                    || cell.underline_color != cur_ul_color
                {
                    write_sgr_reset(&mut body);
                    if cell.bold {
                        body.extend_from_slice(b"\x1b[1m");
                    }
                    if cell.italic {
                        body.extend_from_slice(b"\x1b[3m");
                    }
                    if let Some(fg) = cell.fg {
                        write_sgr_fg_rgb(&mut body, fg);
                    }
                    if let Some(bg) = cell.bg {
                        write_sgr_bg_rgb(&mut body, bg);
                    }
                    if cell.underline != UnderlineStyle::None {
                        write_sgr_underline_style(&mut body, cell.underline);
                    }
                    if let Some(uc) = cell.underline_color {
                        write_sgr_underline_color_rgb(&mut body, uc);
                    }
                    cur_bold = cell.bold;
                    cur_italic = cell.italic;
                    cur_fg = cell.fg;
                    cur_bg = cell.bg;
                    cur_ul = cell.underline;
                    cur_ul_color = cell.underline_color;
                }
                let mut utf8 = [0u8; 4];
                body.extend_from_slice(cell.ch.encode_utf8(&mut utf8).as_bytes());
                last_cursor = Some((r, c + 1));
                self.front[idx] = cell.clone();
            }
        }

        if dirty > 0 {
            out.extend_from_slice(DEC_SYNC_BEGIN);
            out.extend_from_slice(&body);
            write_sgr_reset(out);
            out.extend_from_slice(DEC_SYNC_END);
        }
        dirty
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn differential_render_emits_dec2026_only_for_dirty_cells() {
        let mut screen = TtyScreen::new(10, 4);
        screen.set_cell(
            1,
            3,
            TtyCell {
                ch: 'A',
                fg: Some([10, 20, 30]),
                bg: Some([1, 2, 3]),
                underline: UnderlineStyle::Curly,
                underline_color: Some([255, 40, 80]),
                bold: true,
                italic: false,
            },
        );
        let mut out = Vec::new();
        assert_eq!(screen.render_diff(&mut out), 1);
        let s = core::str::from_utf8(&out).unwrap();
        assert!(s.starts_with("\x1b[?2026h"));
        assert!(s.ends_with("\x1b[?2026l"));
        assert!(s.contains("\x1b[2;4H"));
        assert!(s.contains("\x1b[38;2;10;20;30m"));
        assert!(s.contains("\x1b[48;2;1;2;3m"));
        assert!(s.contains("\x1b[4:3m"));
        assert!(s.contains("\x1b[58:2::255:40:80m"));
        assert!(s.contains('A'));

        let mut second = Vec::new();
        assert_eq!(screen.render_diff(&mut second), 0);
        assert!(second.is_empty());
    }

    #[test]
    fn quad_projection_marks_undercurl_and_resize_resets() {
        let mut screen = TtyScreen::new(8, 3);
        let quad = QuadPrimitive {
            rgba: [1.0, 0.0, 0.0, 1.0],
            x: 10.0,
            y: 16.0,
            w: 20.0,
            h: 16.0,
            kind: QuadKind::Undercurl as u32,
            ..QuadPrimitive::default()
        };
        screen.project_quads_and_undercurls(10.0, 16.0, &[quad]);
        let cell = screen.cell_mut(1, 1).unwrap().clone();
        assert_eq!(cell.underline, UnderlineStyle::Curly);
        assert_eq!(cell.underline_color, Some([255, 0, 0]));

        screen.resize(12, 5);
        assert_eq!(screen.cols(), 12);
        assert_eq!(screen.rows(), 5);
        assert_eq!(screen.cell_mut(1, 1).unwrap().underline, UnderlineStyle::None);
    }
}
