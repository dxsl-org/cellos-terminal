// SPDX-License-Identifier: MIT
//! Contract test: frames drawn by `ratatui-core` through a minimal ANSI backend are
//! fed, as bytes, to `ByteSink` + `TerminalGrid`, and every screen cell must equal the
//! cell of Ratatui's own `Buffer` (symbol, colours, bold, inverse; dim, italic and
//! underline are not part of the screen model).

extern crate std;

use core::fmt::{self, Write as _};
use std::cell::RefCell;
use std::rc::Rc;
use std::string::String;
use std::vec::Vec;

use ratatui_core::backend::{Backend, ClearType, WindowSize};
use ratatui_core::buffer::{Buffer, Cell as RatCell};
use ratatui_core::layout::{Position, Size};
use ratatui_core::style::{Color, Modifier, Style};
use ratatui_core::terminal::{Frame, Terminal};
use unicode_width::UnicodeWidthStr;

use crate::grid::{Color as GridColor, TerminalGrid, Width};
use crate::sink::ByteSink;

/// The backend's byte output, readable while the backend lives.
#[derive(Clone, Default)]
struct Wire(Rc<RefCell<Vec<u8>>>);

impl Wire {
    fn take(&self) -> Vec<u8> {
        core::mem::take(&mut self.0.borrow_mut())
    }

    fn push(&self, bytes: &[u8]) {
        self.0.borrow_mut().extend_from_slice(bytes);
    }
}

#[derive(Debug)]
struct TestError;

impl fmt::Display for TestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("test backend error")
    }
}

impl core::error::Error for TestError {}

#[derive(Clone, Copy, PartialEq, Eq)]
struct TestPen {
    fg: Color,
    bg: Color,
    modifier: Modifier,
}

impl Default for TestPen {
    fn default() -> Self {
        Self {
            fg: Color::Reset,
            bg: Color::Reset,
            modifier: Modifier::empty(),
        }
    }
}

struct AnsiTestBackend {
    wire: Wire,
    buf: String,
    cols: u16,
    rows: u16,
    cursor: Option<Position>,
    pen: TestPen,
    tui_mode: bool,
}

impl AnsiTestBackend {
    fn new(wire: Wire, cols: u16, rows: u16) -> Self {
        Self {
            wire,
            buf: String::new(),
            cols,
            rows,
            cursor: None,
            pen: TestPen::default(),
            tui_mode: false,
        }
    }

    fn set_size(&mut self, cols: u16, rows: u16) {
        self.cols = cols;
        self.rows = rows;
        self.cursor = None;
    }

    fn enter_tui_mode(&mut self) {
        self.tui_mode = true;
        self.wire.push(b"\x1b[?1049h\x1b[?25l\x1b[?2004h");
        self.cursor = None;
        self.pen = TestPen::default();
    }

    fn write_sgr(&mut self, next: TestPen) {
        if next == self.pen {
            return;
        }
        self.buf.push_str("\x1b[0");
        if next.modifier.contains(Modifier::BOLD) {
            self.buf.push_str(";1");
        }
        if next.modifier.contains(Modifier::DIM) {
            self.buf.push_str(";2");
        }
        if next.modifier.contains(Modifier::ITALIC) {
            self.buf.push_str(";3");
        }
        if next.modifier.contains(Modifier::UNDERLINED) {
            self.buf.push_str(";4");
        }
        if next.modifier.contains(Modifier::REVERSED) {
            self.buf.push_str(";7");
        }
        write_color(&mut self.buf, next.fg, false);
        write_color(&mut self.buf, next.bg, true);
        self.buf.push('m');
        self.pen = next;
    }
}

impl Drop for AnsiTestBackend {
    fn drop(&mut self) {
        if self.tui_mode {
            self.wire.push(b"\x1b[?2004l\x1b[?25h\x1b[?1049l");
        }
    }
}

fn write_color(out: &mut String, color: Color, bg: bool) {
    let base: u8 = if bg { 40 } else { 30 };
    match color {
        Color::Reset => {}
        Color::Black => {
            let _ = write!(out, ";{}", base);
        }
        Color::Red => {
            let _ = write!(out, ";{}", base + 1);
        }
        Color::Green => {
            let _ = write!(out, ";{}", base + 2);
        }
        Color::Yellow => {
            let _ = write!(out, ";{}", base + 3);
        }
        Color::Blue => {
            let _ = write!(out, ";{}", base + 4);
        }
        Color::Magenta => {
            let _ = write!(out, ";{}", base + 5);
        }
        Color::Cyan => {
            let _ = write!(out, ";{}", base + 6);
        }
        Color::Gray => {
            let _ = write!(out, ";{}", base + 7);
        }
        Color::DarkGray => {
            let _ = write!(out, ";{}", base + 60);
        }
        Color::LightRed => {
            let _ = write!(out, ";{}", base + 61);
        }
        Color::LightGreen => {
            let _ = write!(out, ";{}", base + 62);
        }
        Color::LightYellow => {
            let _ = write!(out, ";{}", base + 63);
        }
        Color::LightBlue => {
            let _ = write!(out, ";{}", base + 64);
        }
        Color::LightMagenta => {
            let _ = write!(out, ";{}", base + 65);
        }
        Color::LightCyan => {
            let _ = write!(out, ";{}", base + 66);
        }
        Color::White => {
            let _ = write!(out, ";{}", base + 67);
        }
        Color::Indexed(n) => {
            let _ = write!(out, ";{};5;{}", base + 8, n);
        }
        Color::Rgb(r, g, b) => {
            let _ = write!(out, ";{};2;{};{};{}", base + 8, r, g, b);
        }
    }
}

impl Backend for AnsiTestBackend {
    type Error = TestError;

    fn draw<'a, I>(&mut self, content: I) -> Result<(), Self::Error>
    where
        I: Iterator<Item = (u16, u16, &'a RatCell)>,
    {
        for (x, y, cell) in content {
            let pos = Position::new(x, y);
            if self.cursor != Some(pos) {
                let _ = write!(self.buf, "\x1b[{};{}H", y + 1, x + 1);
            }
            self.write_sgr(TestPen {
                fg: cell.fg,
                bg: cell.bg,
                modifier: cell.modifier,
            });
            let sym = cell.symbol();
            self.buf.push_str(sym);
            let w = sym.width().max(1) as u16;
            self.cursor = if x + w < self.cols {
                Some(Position::new(x + w, y))
            } else {
                None
            };
        }
        Ok(())
    }

    fn hide_cursor(&mut self) -> Result<(), Self::Error> {
        self.buf.push_str("\x1b[?25l");
        Ok(())
    }

    fn show_cursor(&mut self) -> Result<(), Self::Error> {
        self.buf.push_str("\x1b[?25h");
        Ok(())
    }

    fn get_cursor_position(&mut self) -> Result<Position, Self::Error> {
        Ok(self.cursor.unwrap_or(Position::ORIGIN))
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> Result<(), Self::Error> {
        let pos = position.into();
        let _ = write!(self.buf, "\x1b[{};{}H", pos.y + 1, pos.x + 1);
        self.cursor = Some(pos);
        Ok(())
    }

    fn clear(&mut self) -> Result<(), Self::Error> {
        self.write_sgr(TestPen::default());
        self.buf.push_str("\x1b[2J\x1b[1;1H");
        self.cursor = Some(Position::ORIGIN);
        Ok(())
    }

    fn clear_region(&mut self, clear_type: ClearType) -> Result<(), Self::Error> {
        match clear_type {
            ClearType::All => self.clear(),
            ClearType::AfterCursor => {
                self.buf.push_str("\x1b[0J");
                Ok(())
            }
            ClearType::BeforeCursor => {
                self.buf.push_str("\x1b[1J");
                Ok(())
            }
            ClearType::CurrentLine => {
                self.buf.push_str("\x1b[2K");
                Ok(())
            }
            ClearType::UntilNewLine => {
                self.buf.push_str("\x1b[0K");
                Ok(())
            }
        }
    }

    fn size(&self) -> Result<Size, Self::Error> {
        Ok(Size::new(self.cols, self.rows))
    }

    fn window_size(&mut self) -> Result<WindowSize, Self::Error> {
        Ok(WindowSize {
            columns_rows: Size::new(self.cols, self.rows),
            pixels: Size::ZERO,
        })
    }

    fn flush(&mut self) -> Result<(), Self::Error> {
        if !self.buf.is_empty() {
            self.wire.push(self.buf.as_bytes());
            self.buf.clear();
        }
        Ok(())
    }
}

/// The emulator on the other end of the wire.
struct Screen {
    grid: TerminalGrid,
    sink: ByteSink,
}

impl Screen {
    fn new(cols: u16, rows: u16) -> Self {
        Self {
            grid: TerminalGrid::new(cols.into(), rows.into()),
            sink: ByteSink::new(),
        }
    }

    /// Feed in uneven chunks so sequences are split like stream frames split them.
    fn feed(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(37) {
            self.sink.feed(&mut self.grid, chunk);
        }
        assert!(self.sink.is_ground());
    }
}

fn grid_color(color: Color) -> GridColor {
    match color {
        Color::Reset => GridColor::Default,
        Color::Black => GridColor::Indexed(0),
        Color::Red => GridColor::Indexed(1),
        Color::Green => GridColor::Indexed(2),
        Color::Yellow => GridColor::Indexed(3),
        Color::Blue => GridColor::Indexed(4),
        Color::Magenta => GridColor::Indexed(5),
        Color::Cyan => GridColor::Indexed(6),
        Color::Gray => GridColor::Indexed(7),
        Color::DarkGray => GridColor::Indexed(8),
        Color::LightRed => GridColor::Indexed(9),
        Color::LightGreen => GridColor::Indexed(10),
        Color::LightYellow => GridColor::Indexed(11),
        Color::LightBlue => GridColor::Indexed(12),
        Color::LightMagenta => GridColor::Indexed(13),
        Color::LightCyan => GridColor::Indexed(14),
        Color::White => GridColor::Indexed(15),
        Color::Indexed(n) => GridColor::Indexed(n),
        Color::Rgb(r, g, b) => GridColor::Rgb(r, g, b),
    }
}

/// Every cell of `buffer` equals the emulator's cell; trailing halves of wide symbols
/// are trailing cells on the screen.
fn assert_screen_matches(screen: &Screen, buffer: &Buffer) {
    let area = buffer.area;
    assert_eq!(
        (screen.grid.cols, screen.grid.rows),
        (usize::from(area.width), usize::from(area.height))
    );
    for y in 0..area.height {
        let mut skip = 0;
        for x in 0..area.width {
            let cell = screen.grid.cell_at(x.into(), y.into()).unwrap();
            if skip > 0 {
                skip -= 1;
                assert_eq!(
                    cell.width,
                    Width::Trail,
                    "({x},{y}) should be a trailing half"
                );
                continue;
            }
            let expected = &buffer[(x, y)];
            let symbol: String = core::iter::once(cell.ch).chain(cell.mark).collect();
            let at = (x, y, expected.symbol());
            assert_eq!(symbol, expected.symbol(), "symbol at {at:?}");
            // ratatui-core >= 0.1.2 skips re-emitting a wide character's cleared trailing
            // blank cell when bg is Reset and no blank-visible modifier is set, because fg
            // on an un-reversed space is invisible.
            if symbol != " " || expected.modifier.contains(Modifier::REVERSED) {
                assert_eq!(cell.pen.fg, grid_color(expected.fg), "fg at {at:?}");
            }
            assert_eq!(cell.pen.bg, grid_color(expected.bg), "bg at {at:?}");
            assert_eq!(
                cell.pen.bold,
                expected.modifier.contains(Modifier::BOLD),
                "bold at {at:?}"
            );
            assert_eq!(
                cell.pen.inverse,
                expected.modifier.contains(Modifier::REVERSED),
                "inverse at {at:?}"
            );
            let width = expected.symbol().width();
            assert_eq!(
                cell.width,
                if width == 2 {
                    Width::Wide
                } else {
                    Width::Narrow
                },
                "width at {at:?}"
            );
            skip = width.saturating_sub(1);
        }
    }
}

const NAMED: [Color; 17] = [
    Color::Reset,
    Color::Black,
    Color::Red,
    Color::Green,
    Color::Yellow,
    Color::Blue,
    Color::Magenta,
    Color::Cyan,
    Color::Gray,
    Color::DarkGray,
    Color::LightRed,
    Color::LightGreen,
    Color::LightYellow,
    Color::LightBlue,
    Color::LightMagenta,
    Color::LightCyan,
    Color::White,
];

fn first_frame(frame: &mut Frame) {
    let area = frame.area();
    let buf = frame.buffer_mut();
    for (i, color) in NAMED.iter().enumerate() {
        let x = i as u16 * 3;
        buf.set_string(x, 0, "fg", Style::new().fg(*color));
        buf.set_string(x, 1, "bg", Style::new().bg(*color).fg(NAMED[16 - i]));
    }
    buf.set_string(
        0,
        2,
        "idx",
        Style::new().fg(Color::Indexed(200)).bg(Color::Indexed(17)),
    );
    buf.set_string(
        4,
        2,
        "rgb",
        Style::new()
            .fg(Color::Rgb(1, 2, 3))
            .bg(Color::Rgb(250, 128, 0)),
    );
    buf.set_string(8, 2, "B", Style::new().add_modifier(Modifier::BOLD));
    buf.set_string(
        9,
        2,
        "R",
        Style::new()
            .add_modifier(Modifier::REVERSED)
            .fg(Color::Green),
    );
    buf.set_string(
        10,
        2,
        "DIU",
        Style::new().add_modifier(Modifier::DIM | Modifier::ITALIC | Modifier::UNDERLINED),
    );
    buf.set_string(
        14,
        2,
        "all",
        Style::new()
            .red()
            .on_blue()
            .add_modifier(Modifier::BOLD | Modifier::REVERSED | Modifier::DIM),
    );
    buf.set_string(
        0,
        3,
        "wide 世界 and e\u{301}t\u{e9} ok",
        Style::new().yellow(),
    );
    buf.set_string(area.width - 2, 4, "界", Style::new().cyan().bold());
    buf.set_string(0, 5, "erase me later", Style::new().on_magenta());
    buf.set_string(
        area.width - 3,
        area.height - 1,
        "end",
        Style::new().white().on_red(),
    );
}

fn second_frame(frame: &mut Frame) {
    let area = frame.area();
    let buf = frame.buffer_mut();
    for (i, color) in NAMED.iter().enumerate() {
        let x = i as u16 * 3;
        buf.set_string(
            x,
            0,
            "FG",
            Style::new()
                .fg(NAMED[(i + 5) % 17])
                .add_modifier(Modifier::BOLD),
        );
        buf.set_string(x, 1, "bg", Style::new().bg(*color).fg(NAMED[16 - i]));
    }
    buf.set_string(
        0,
        3,
        "wide ab界d and e\u{301}t\u{e9} ok",
        Style::new().yellow(),
    );
    buf.set_string(area.width - 2, 4, "xy", Style::new());
    buf.set_string(0, 4, "世", Style::new().on_green());
    buf.set_string(
        area.width - 3,
        area.height - 1,
        "END",
        Style::new().white().on_red().reversed(),
    );
    frame.set_cursor_position(Position::new(5, 6));
}

#[test]
fn backend_frames_round_trip_through_the_emulator_cell_for_cell() {
    let (cols, rows) = (60, 8);
    let wire = Wire::default();
    let mut terminal = Terminal::new(AnsiTestBackend::new(wire.clone(), cols, rows)).unwrap();
    let mut screen = Screen::new(cols, rows);

    let expected = terminal.draw(first_frame).unwrap().buffer.clone();
    screen.feed(&wire.take());
    assert_screen_matches(&screen, &expected);
    assert!(!screen.grid.cursor_visible());

    let expected = terminal.draw(second_frame).unwrap().buffer.clone();
    let diff = wire.take();
    screen.feed(&diff);
    assert_screen_matches(&screen, &expected);
    assert!(screen.grid.cursor_visible());
    assert_eq!((screen.grid.cursor_x, screen.grid.cursor_y), (5, 6));
    assert!(!diff.windows(4).any(|w| w == b"\x1b[2J"));

    let expected = terminal.draw(|_| {}).unwrap().buffer.clone();
    screen.feed(&wire.take());
    assert_screen_matches(&screen, &expected);
}

#[test]
fn a_resize_redraws_the_whole_frame_at_the_new_size() {
    let wire = Wire::default();
    let mut terminal = Terminal::new(AnsiTestBackend::new(wire.clone(), 40, 6)).unwrap();
    let mut screen = Screen::new(40, 6);
    terminal.draw(first_frame).unwrap();
    screen.feed(&wire.take());

    terminal.backend_mut().set_size(64, 10);
    screen.grid.resize(64, 10).unwrap();
    let expected = terminal.draw(second_frame).unwrap().buffer.clone();
    screen.feed(&wire.take());
    assert_screen_matches(&screen, &expected);
}

#[test]
fn the_tui_screen_mode_enters_and_leaves_the_alternate_screen_around_the_frames() {
    let (cols, rows) = (50, 7);
    let mut screen = Screen::new(cols, rows);
    screen.feed(b"Cellos > tui-demo\r\n");
    let prompt: Vec<String> = (0..usize::from(rows))
        .map(|r| row_text(&screen.grid, r))
        .collect();
    let cursor = (screen.grid.cursor_x, screen.grid.cursor_y);

    let wire = Wire::default();
    {
        let mut backend = AnsiTestBackend::new(wire.clone(), cols, rows);
        backend.enter_tui_mode();
        let mut terminal = Terminal::new(backend).unwrap();
        let expected = terminal.draw(first_frame).unwrap().buffer.clone();
        screen.feed(&wire.take());
        assert!(screen.grid.alternate_active() && screen.grid.bracketed_paste());
        assert_screen_matches(&screen, &expected);
        let expected = terminal.draw(second_frame).unwrap().buffer.clone();
        screen.feed(&wire.take());
        assert_screen_matches(&screen, &expected);
    }
    screen.feed(&wire.take());
    assert!(
        !screen.grid.alternate_active()
            && screen.grid.cursor_visible()
            && !screen.grid.bracketed_paste()
    );
    let after: Vec<String> = (0..usize::from(rows))
        .map(|r| row_text(&screen.grid, r))
        .collect();
    assert_eq!(after, prompt);
    assert_eq!((screen.grid.cursor_x, screen.grid.cursor_y), cursor);
}

fn row_text(grid: &TerminalGrid, r: usize) -> String {
    let text: String = (0..grid.cols)
        .map(|c| grid.cell_at(c, r).unwrap().ch)
        .collect();
    text.trim_end().into()
}
