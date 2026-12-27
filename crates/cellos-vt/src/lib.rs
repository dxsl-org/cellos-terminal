// SPDX-License-Identifier: MIT
//! Pure Safe-Rust `#![no_std]` VT100/ANSI terminal emulator core (`cellos-vt1`).
//!
//! Provides a streaming ANSI/UTF-8 parser ([`ByteSink`]), a bounded screen and
//! scrollback buffer ([`TerminalGrid`]), and reading-order mouse text selection
//! ([`Selector`], [`Selection`], [`Geometry`]).

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

#[cfg(test)]
extern crate std;

pub mod grid;
#[cfg(test)]
mod roundtrip;
pub mod selection;
pub mod sink;

pub use grid::{Color, Pen, TerminalCell, TerminalGrid, Width, MAX_SCROLLBACK_LINES};
pub use selection::{Cell, Geometry, Selection, Selector, DEFAULT_PAD_X, DEFAULT_PAD_Y};
pub use sink::ByteSink;
