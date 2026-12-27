# cellos-terminal

Pure Safe-Rust `#![no_std]` (`#![forbid(unsafe_code)]`) terminal renderer and Lipos widget (`TerminalView`) built on [`cellos-vt`](https://crates.io/crates/cellos-vt) and [`lipos`](https://crates.io/crates/lipos).

## Features

- `TermColors`, `resolve_color`, `cell_colors`: full 16 ANSI + 216-colour 6×6×6 cube + 24-step grayscale + 24-bit RGB mapping with inverse & selection swapping.
- `grid_dims` / `grid_dims_padded`: window-to-grid sizing helper.
- `paint_terminal_grid`: direct `PixelTarget` renderer for bare-metal or custom surfaces.
- `TerminalView`: retained Lipos `Node` widget with reactive updates and mouse text selection.

## License

MIT
