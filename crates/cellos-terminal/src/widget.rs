// SPDX-License-Identifier: MIT
//! Retained Lipos [`Node`] widget ([`TerminalView`]) wrapping [`TerminalGrid`],
//! [`ByteSink`], and [`Selector`].

extern crate alloc;

use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

use cellos_vt::{ByteSink, Geometry, Selector, TerminalGrid};
use lipos::event::{Event, EventCx, MouseButton};
use lipos::layout::{Constraints, Point, Rect, Size};
use lipos::node::{DirtyRegion, LayoutCx, Node, RenderCtx};
use lipos::render::Radii;
use lipos::signal::{Signal, SubscriptionHandle};

use crate::{
    cell_colors, grid_dims_padded, visible_cells, TermColors, TerminalRenderOptions,
    DEFAULT_CELL_H, DEFAULT_CELL_W, DEFAULT_FONT_PX, DEFAULT_PAD_X, DEFAULT_PAD_Y,
};
use lipos_text::fonts::FontId;

struct TerminalState {
    grid: TerminalGrid,
    sink: ByteSink,
    selector: Selector,
}

/// Cloneable controller handle for feeding VT100/ANSI output into a [`TerminalView`]
/// and reading its current grid or mouse selection.
#[derive(Clone)]
pub struct TerminalHandle {
    state: Rc<RefCell<TerminalState>>,
    revision: Signal<u64>,
}

impl TerminalHandle {
    /// Create a new terminal handle with `cols` × `rows` cells.
    pub fn new(cols: usize, rows: usize) -> Self {
        Self {
            state: Rc::new(RefCell::new(TerminalState {
                grid: TerminalGrid::new(cols, rows),
                sink: ByteSink::new(),
                selector: Selector::default(),
            })),
            revision: Signal::new(0),
        }
    }

    /// Feed raw UTF-8 / ANSI bytes into the terminal emulator and trigger a repaint.
    pub fn feed(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        {
            let mut st = self.state.borrow_mut();
            let TerminalState { grid, sink, .. } = &mut *st;
            sink.feed(grid, bytes);
        }
        self.revision.update(|r| *r = r.wrapping_add(1));
    }

    /// Resize the backing grid (if dimensions changed) and clear any active selection.
    pub fn resize(&self, cols: usize, rows: usize) {
        let changed = {
            let mut st = self.state.borrow_mut();
            if st.grid.cols == cols && st.grid.rows == rows {
                false
            } else {
                let _ = st.grid.resize(cols, rows);
                st.selector.clear();
                true
            }
        };
        if changed {
            self.revision.update(|r| *r = r.wrapping_add(1));
        }
    }

    /// Currently selected text, if the user has dragged a non-empty mouse selection.
    pub fn selected_text(&self) -> Option<String> {
        let st = self.state.borrow();
        st.selector.selection().map(|sel| sel.text(&st.grid))
    }

    /// Current `(cols, rows)` dimensions of the terminal grid.
    pub fn dims(&self) -> (usize, usize) {
        let st = self.state.borrow();
        (st.grid.cols, st.grid.rows)
    }

    /// Clear any active selection and trigger a repaint if one was shown.
    pub fn clear_selection(&self) {
        let shown = self.state.borrow_mut().selector.clear();
        if shown {
            self.revision.update(|r| *r = r.wrapping_add(1));
        }
    }

    /// Read-only access to the backing [`TerminalGrid`].
    pub fn with_grid<R>(&self, f: impl FnOnce(&TerminalGrid) -> R) -> R {
        let st = self.state.borrow();
        f(&st.grid)
    }
}

/// Retained Lipos [`Node`] widget that renders a VT100/ANSI terminal grid and handles
/// mouse text selection.
pub struct TerminalView {
    handle: TerminalHandle,
    cell_w: f32,
    cell_h: f32,
    font_px: f32,
    pad_x: f32,
    pad_y: f32,
    auto_resize: bool,
    bounds: Rect,
}

impl TerminalView {
    /// Create a [`TerminalView`] backed by `handle` with default cell metrics.
    pub fn new(handle: TerminalHandle) -> Self {
        Self {
            handle,
            cell_w: DEFAULT_CELL_W,
            cell_h: DEFAULT_CELL_H,
            font_px: DEFAULT_FONT_PX,
            pad_x: DEFAULT_PAD_X,
            pad_y: DEFAULT_PAD_Y,
            auto_resize: true,
            bounds: Rect::ZERO,
        }
    }

    /// Override cell pixel metrics and monospace font size.
    pub fn with_cell_metrics(mut self, cell_w: f32, cell_h: f32, font_px: f32) -> Self {
        self.cell_w = cell_w;
        self.cell_h = cell_h;
        self.font_px = font_px;
        self
    }

    /// Override inner padding around cell `(0, 0)`.
    pub fn with_padding(mut self, pad_x: f32, pad_y: f32) -> Self {
        self.pad_x = pad_x;
        self.pad_y = pad_y;
        self
    }

    /// Control whether `layout()` resizes the backing [`TerminalGrid`] to match the
    /// laid-out pixel size (enabled by default).
    pub fn with_auto_resize(mut self, auto_resize: bool) -> Self {
        self.auto_resize = auto_resize;
        self
    }

    /// Access the underlying [`TerminalHandle`].
    pub fn handle(&self) -> &TerminalHandle {
        &self.handle
    }

    fn geometry(&self) -> Geometry {
        let (cols, rows) = self.handle.dims();
        Geometry::with_padding(self.cell_w, self.cell_h, cols, rows, self.pad_x, self.pad_y)
    }
}

impl Node for TerminalView {
    fn layout(&mut self, constraints: Constraints, _cx: &mut LayoutCx<'_>) -> Size {
        let (cols, rows) = self.handle.dims();
        let natural_w = self.pad_x * 2.0 + cols as f32 * self.cell_w;
        let natural_h = self.pad_y * 2.0 + rows as f32 * self.cell_h;
        let w = if constraints.max.w.is_finite() {
            constraints.max.w.max(constraints.min.w)
        } else {
            natural_w.max(constraints.min.w)
        };
        let h = if constraints.max.h.is_finite() {
            constraints.max.h.max(constraints.min.h)
        } else {
            natural_h.max(constraints.min.h)
        };
        let size = Size::new(w, h);
        self.bounds = Rect::new(constraints.origin.x, constraints.origin.y, size.w, size.h);
        if self.auto_resize && w > 0.0 && h > 0.0 {
            let (next_cols, next_rows) = grid_dims_padded(
                w as u32,
                h as u32,
                self.cell_w,
                self.cell_h,
                self.pad_x,
                self.pad_y,
            );
            let mut st = self.handle.state.borrow_mut();
            if st.grid.cols != next_cols || st.grid.rows != next_rows {
                let _ = st.grid.resize(next_cols, next_rows);
                st.selector.clear();
            }
        }
        size
    }

    fn bounds(&self) -> Rect {
        self.bounds
    }

    fn paint(&self, cx: &mut RenderCtx<'_>) {
        let rect = self.bounds;
        if rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let colors = TermColors::of(cx.theme);
        cx.canvas.fill_rect(rect, colors.bg);
        cx.canvas.push_clip(rect, Radii::ZERO);

        let st = self.handle.state.borrow();
        let opts = TerminalRenderOptions {
            width: rect.w as u32,
            height: rect.h as u32,
            cell_w: self.cell_w,
            cell_h: self.cell_h,
            font_px: self.font_px,
            pad_x: self.pad_x,
            pad_y: self.pad_y,
        };
        let selection = st.selector.selection();

        // Pass 1: cell backgrounds.
        for (col_x, row_y, cell, span, selected) in visible_cells(&st.grid, selection, opts) {
            let (_, bg) = cell_colors(cell, colors, selected);
            if bg != colors.bg {
                cx.canvas.fill_rect(
                    Rect::new(
                        rect.x + col_x,
                        rect.y + row_y,
                        self.cell_w * span as f32,
                        self.cell_h,
                    ),
                    bg,
                );
            }
        }

        // Pass 2: glyphs.
        let fonts = cx.font.fonts();
        for (col_x, row_y, cell, _span, selected) in visible_cells(&st.grid, selection, opts) {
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
            let run = fonts.shape(text, face, self.font_px);
            cx.canvas
                .draw_text_run(Point::new(rect.x + col_x, rect.y + row_y), &run, fg, fonts);
        }

        // Pass 3: cursor block.
        if st.grid.cursor_visible() {
            let cur_x = self.pad_x + st.grid.cursor_x as f32 * self.cell_w;
            let cur_y = self.pad_y + st.grid.cursor_y as f32 * self.cell_h;
            if cur_x + self.cell_w <= rect.w && cur_y + self.cell_h <= rect.h {
                cx.canvas.fill_rect(
                    Rect::new(
                        rect.x + cur_x,
                        rect.y + cur_y + 2.0,
                        self.cell_w,
                        (self.cell_h - 4.0).max(1.0),
                    ),
                    colors.cursor,
                );
            }
        }

        cx.canvas.pop_clip();
    }

    fn event(&mut self, event: &Event, cx: &EventCx<'_>) -> bool {
        let geom = self.geometry();
        match event {
            Event::MouseMove { pos } => {
                let lx = (pos.x - self.bounds.x) as i32;
                let ly = (pos.y - self.bounds.y) as i32;
                let changed = self
                    .handle
                    .state
                    .borrow_mut()
                    .selector
                    .on_move(lx, ly, geom);
                if changed {
                    cx.repaint(self.bounds);
                }
                changed
            }
            Event::MousePress {
                pos,
                button: MouseButton::Left,
            } => {
                if !self.bounds.contains(*pos) {
                    return false;
                }
                let lx = (pos.x - self.bounds.x) as i32;
                let ly = (pos.y - self.bounds.y) as i32;
                let mut st = self.handle.state.borrow_mut();
                let mut changed = st.selector.on_move(lx, ly, geom);
                changed |= st.selector.on_press(geom);
                if changed {
                    cx.repaint(self.bounds);
                }
                true
            }
            Event::MouseRelease {
                button: MouseButton::Left,
                ..
            } => {
                self.handle.state.borrow_mut().selector.on_release();
                false
            }
            _ => false,
        }
    }

    fn collect_dirty_handles(&mut self, region: DirtyRegion) -> Vec<SubscriptionHandle> {
        let bounds = self.bounds;
        vec![self.handle.revision.subscribe(move || {
            region.borrow_mut().mark(bounds);
        })]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handle_feeds_and_resizes_grid() {
        let handle = TerminalHandle::new(40, 12);
        handle.feed(b"hello world");
        assert_eq!(handle.dims(), (40, 12));
        handle.with_grid(|g| {
            assert_eq!(g.cell_at(0, 0).unwrap().ch, 'h');
            assert_eq!(g.cell_at(4, 0).unwrap().ch, 'o');
        });
        handle.resize(80, 24);
        assert_eq!(handle.dims(), (80, 24));
    }
}
