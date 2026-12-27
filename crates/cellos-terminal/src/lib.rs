// SPDX-License-Identifier: MIT
//! Pure Safe-Rust `#![no_std]` terminal surface renderer and Lipos widget built on
//! [`cellos_vt`].

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

#[cfg(test)]
extern crate std;

pub mod widget;

pub use cellos_vt::{
    self, ByteSink, Cell, Color as GridColor, Geometry, Pen, Selection, Selector, TerminalCell,
    TerminalGrid, Width, DEFAULT_PAD_X, DEFAULT_PAD_Y, MAX_SCROLLBACK_LINES,
};
pub use widget::{TerminalHandle, TerminalView};

use lipos::render::{Color, PixelTarget};
use lipos::surface::fill_rect;
use lipos::theme::Theme;
use lipos_text::fonts::{FontId, Fonts};

/// Default monospace cell width in pixels.
pub const DEFAULT_CELL_W: f32 = 9.0;
/// Default monospace cell height in pixels.
pub const DEFAULT_CELL_H: f32 = 18.0;
/// Default monospace font size in pixels.
pub const DEFAULT_FONT_PX: f32 = 14.0;
/// Minimum grid columns returned by [`grid_dims`].
pub const MIN_COLS: usize = 40;
/// Maximum grid columns returned by [`grid_dims`].
pub const MAX_COLS: usize = 300;
/// Minimum grid rows returned by [`grid_dims`].
pub const MIN_ROWS: usize = 12;
/// Maximum grid rows returned by [`grid_dims`].
pub const MAX_ROWS: usize = 120;

/// Default text, window background, and cursor colours taken from a Lipos [`Theme`].
/// Explicit ANSI/indexed/RGB cell colours keep their own values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TermColors {
    pub fg: Color,
    pub bg: Color,
    /// Translucent block over the cursor cell so the glyph underneath stays visible.
    pub cursor: Color,
}

impl TermColors {
    /// Default alpha channel for the translucent cursor block.
    pub const CURSOR_ALPHA: u8 = 160;

    /// Derive default terminal colours from a Lipos [`Theme`].
    pub fn of(theme: &dyn Theme) -> Self {
        Self {
            fg: theme.text_primary(),
            bg: theme.bg(),
            cursor: theme.accent().with_alpha(Self::CURSOR_ALPHA),
        }
    }
}

/// Grid size for a viewport using [`DEFAULT_PAD_X`] and [`DEFAULT_PAD_Y`].
///
/// Computes the whole cells that fit right of `DEFAULT_PAD_X` and below `DEFAULT_PAD_Y`,
/// clamped to `[MIN_COLS..=MAX_COLS]` × `[MIN_ROWS..=MAX_ROWS]`.
pub fn grid_dims(width: u32, height: u32, cell_w: f32, cell_h: f32) -> (usize, usize) {
    grid_dims_padded(width, height, cell_w, cell_h, DEFAULT_PAD_X, DEFAULT_PAD_Y)
}

/// Grid size for a viewport with explicit padding around cell `(0, 0)`.
pub fn grid_dims_padded(
    width: u32,
    height: u32,
    cell_w: f32,
    cell_h: f32,
    pad_x: f32,
    pad_y: f32,
) -> (usize, usize) {
    let cols = ((width as f32 - pad_x).max(0.0) / cell_w) as usize;
    let rows = ((height as f32 - pad_y).max(0.0) / cell_h) as usize;
    (
        cols.clamp(MIN_COLS, MAX_COLS),
        rows.clamp(MIN_ROWS, MAX_ROWS),
    )
}

/// The 16 ANSI colours (SGR 30–37 / 90–97 and palette indexes 0–15).
pub const ANSI_PALETTE: [(u8, u8, u8); 16] = [
    (0, 0, 0),
    (205, 49, 49),
    (13, 188, 121),
    (229, 229, 16),
    (36, 114, 200),
    (188, 63, 188),
    (17, 168, 205),
    (229, 229, 229),
    (102, 102, 102),
    (241, 76, 76),
    (35, 209, 139),
    (245, 245, 67),
    (59, 142, 234),
    (214, 112, 214),
    (41, 184, 219),
    (255, 255, 255),
];

/// Resolve a [`GridColor`] to a concrete BGRA [`Color`]: ANSI 16, the 6×6×6 cube
/// (16–231), the grayscale ramp (232–255), or 24-bit RGB.
pub fn resolve_color(color: GridColor, default: Color) -> Color {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    match color {
        GridColor::Default => default,
        GridColor::Rgb(r, g, b) => Color::rgb(r, g, b),
        GridColor::Indexed(n @ 0..=15) => {
            let (r, g, b) = ANSI_PALETTE[n as usize];
            Color::rgb(r, g, b)
        }
        GridColor::Indexed(n @ 16..=231) => {
            let i = (n - 16) as usize;
            Color::rgb(LEVELS[i / 36], LEVELS[i / 6 % 6], LEVELS[i % 6])
        }
        GridColor::Indexed(n) => {
            let v = 8 + 10 * (n - 232);
            Color::rgb(v, v, v)
        }
    }
}

/// Foreground and background pixels of a cell. Inverse swaps the resolved pair, and
/// selection swaps it again (a selected inverse cell shows its plain colours).
pub fn cell_colors(cell: &TerminalCell, colors: TermColors, selected: bool) -> (Color, Color) {
    let fg = resolve_color(cell.pen.fg, colors.fg);
    let bg = resolve_color(cell.pen.bg, colors.bg);
    if cell.pen.inverse != selected {
        (bg, fg)
    } else {
        (fg, bg)
    }
}

/// Rendering geometry and typography options for [`paint_terminal_grid`].
#[derive(Clone, Copy, Debug)]
pub struct TerminalRenderOptions {
    pub width: u32,
    pub height: u32,
    pub cell_w: f32,
    pub cell_h: f32,
    pub font_px: f32,
    pub pad_x: f32,
    pub pad_y: f32,
}

impl TerminalRenderOptions {
    /// Default options for a viewport of `(width, height)` pixels.
    pub const fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            cell_w: DEFAULT_CELL_W,
            cell_h: DEFAULT_CELL_H,
            font_px: DEFAULT_FONT_PX,
            pad_x: DEFAULT_PAD_X,
            pad_y: DEFAULT_PAD_Y,
        }
    }
}

/// Paint `grid` directly onto a Lipos [`PixelTarget`] in physical pixels.
///
/// Draws the window backdrop, non-default cell backgrounds, shaped monospace glyphs
/// (`FontId::MONO` / `FontId::MONO_BOLD`) with combining marks, and the cursor block
/// when visible, then marks the surface damaged.
pub fn paint_terminal_grid(
    surf: &mut dyn PixelTarget,
    fonts: &Fonts,
    grid: &TerminalGrid,
    selection: Option<&Selection>,
    colors: TermColors,
    opts: TerminalRenderOptions,
) {
    let sw = opts.width;
    let sh = opts.height;
    let (surf_w, surf_h) = surf.size();
    let stride = surf.stride();
    fill_rect(surf, 0, 0, sw, sh, colors.bg);

    // Pass 1: cell backgrounds that differ from the window background.
    for (col_x, row_y, cell, span, selected) in visible_cells(grid, selection, opts) {
        let (_, bg) = cell_colors(cell, colors, selected);
        if bg != colors.bg {
            fill_rect(
                surf,
                col_x as i32,
                row_y as i32,
                (opts.cell_w * span as f32) as u32,
                opts.cell_h as u32,
                bg,
            );
        }
    }

    // Pass 2: glyphs (character plus optional combining mark).
    for (col_x, row_y, cell, span, selected) in visible_cells(grid, selection, opts) {
        if cell.ch == ' ' && cell.mark.is_none() {
            continue;
        }
        let mut buf = [0u8; 8];
        let len = cell.ch.encode_utf8(&mut buf).len();
        let len = len
            + cell
                .mark
                .map_or(0, |mark| mark.encode_utf8(&mut buf[len..]).len());
        let text = core::str::from_utf8(&buf[..len]).unwrap_or("\u{fffd}");
        let (fg, _) = cell_colors(cell, colors, selected);
        let face = if cell.pen.bold {
            FontId::MONO_BOLD
        } else {
            FontId::MONO
        };
        let clip = (
            col_x as i32,
            row_y as i32,
            (col_x + opts.cell_w * span as f32) as i32 + 2,
            (row_y + opts.cell_h) as i32,
        );
        let run = fonts.shape(text, face, opts.font_px);
        fonts.draw_run(
            surf.pixels_mut(),
            (surf_w, surf_h, stride),
            (col_x, row_y),
            &run,
            [fg.b(), fg.g(), fg.r(), fg.a()],
            clip,
        );
    }

    // Pass 3: translucent cursor block unless hidden (?25l).
    if grid.cursor_visible() {
        let cur_x = opts.pad_x + grid.cursor_x as f32 * opts.cell_w;
        let cur_y = opts.pad_y + grid.cursor_y as f32 * opts.cell_h;
        if cur_x + opts.cell_w <= sw as f32 && cur_y + opts.cell_h <= sh as f32 {
            fill_rect(
                surf,
                cur_x as i32,
                cur_y as i32 + 2,
                opts.cell_w as u32,
                (opts.cell_h - 4.0).max(1.0) as u32,
                colors.cursor,
            );
        }
    }

    surf.damage_all();
}

pub(crate) fn visible_cells<'a>(
    grid: &'a TerminalGrid,
    selection: Option<&'a Selection>,
    opts: TerminalRenderOptions,
) -> impl Iterator<Item = (f32, f32, &'a TerminalCell, usize, bool)> + 'a {
    let (sw, sh) = (opts.width as f32, opts.height as f32);
    let (cell_w, cell_h) = (opts.cell_w, opts.cell_h);
    let (pad_x, pad_y) = (opts.pad_x, opts.pad_y);
    (0..grid.rows)
        .map(move |r| (r, pad_y + r as f32 * cell_h))
        .take_while(move |&(_, row_y)| row_y + cell_h <= sh)
        .flat_map(move |(r, row_y)| {
            (0..grid.cols)
                .map(move |c| (c, pad_x + c as f32 * cell_w))
                .take_while(move |&(_, col_x)| col_x + cell_w <= sw)
                .filter_map(move |(c, col_x)| {
                    let cell = grid.cell_at(c, r)?;
                    let span = match cell.width {
                        Width::Trail => return None,
                        Width::Wide => 2,
                        Width::Narrow => 1,
                    };
                    let selected = selection.is_some_and(|s| s.contains(c, r));
                    Some((col_x, row_y, cell, span, selected))
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lipos::render::BufferTarget;

    #[test]
    fn grid_dims_matches_viewport_and_clamps() {
        assert_eq!(grid_dims(720, 480, 9.0, 18.0), (79, 26));
        assert_eq!(grid_dims(10, 10, 9.0, 18.0), (MIN_COLS, MIN_ROWS));
        assert_eq!(grid_dims(10_000, 10_000, 9.0, 18.0), (MAX_COLS, MAX_ROWS));
    }

    #[test]
    fn resolve_color_covers_ansi_cube_gray_and_rgb() {
        let def = Color::rgb(1, 2, 3);
        assert_eq!(resolve_color(GridColor::Default, def), def);
        assert_eq!(
            resolve_color(GridColor::Indexed(1), def),
            Color::rgb(205, 49, 49)
        );
        assert_eq!(
            resolve_color(GridColor::Indexed(16), def),
            Color::rgb(0, 0, 0)
        );
        assert_eq!(
            resolve_color(GridColor::Indexed(231), def),
            Color::rgb(255, 255, 255)
        );
        assert_eq!(
            resolve_color(GridColor::Indexed(232), def),
            Color::rgb(8, 8, 8)
        );
        assert_eq!(
            resolve_color(GridColor::Rgb(10, 20, 30), def),
            Color::rgb(10, 20, 30)
        );
    }

    #[test]
    fn cell_colors_swaps_on_inverse_xor_selection() {
        let colors = TermColors {
            fg: Color::WHITE,
            bg: Color::BLACK,
            cursor: Color::CYAN,
        };
        let mut cell = TerminalCell::BLANK;
        assert_eq!(
            cell_colors(&cell, colors, false),
            (Color::WHITE, Color::BLACK)
        );
        assert_eq!(
            cell_colors(&cell, colors, true),
            (Color::BLACK, Color::WHITE)
        );
        cell.pen.inverse = true;
        assert_eq!(
            cell_colors(&cell, colors, false),
            (Color::BLACK, Color::WHITE)
        );
        assert_eq!(
            cell_colors(&cell, colors, true),
            (Color::WHITE, Color::BLACK)
        );
    }

    #[test]
    fn paint_terminal_grid_fills_background_and_cursor() {
        let mut target = BufferTarget::new(200, 100);
        let fonts = Fonts::new();
        let mut grid = TerminalGrid::new(20, 5);
        let mut sink = ByteSink::new();
        sink.feed(&mut grid, b"hello");
        let colors = TermColors {
            fg: Color::WHITE,
            bg: Color::rgb(16, 20, 28),
            cursor: Color::rgba(100, 180, 255, 160),
        };
        paint_terminal_grid(
            &mut target,
            &fonts,
            &grid,
            None,
            colors,
            TerminalRenderOptions::new(200, 100),
        );
        assert!(target.take_damage().is_some());
        // Pixel (0, 0) should be the background colour (BGRA).
        assert_eq!(&target.pixels()[0..4], &[28, 20, 16, 255]);
    }
}
