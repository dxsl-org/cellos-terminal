# cellos-terminal

Pure Safe-Rust `#![no_std]` VT100/ANSI terminal emulator core (`cellos-vt`) and Lipos pixel-surface renderer + widget (`cellos-terminal`).

## Crates

- **`cellos-vt`**: Zero-`unsafe` `#![no_std]` (`alloc`) VT100/ANSI state machine (`ByteSink`), scrollback & alternate-screen cell grid (`TerminalGrid`), Unicode wide/combining-mark width handling, and mouse text selection (`Selector`, `Selection`, `Geometry`).
- **`cellos-terminal`**: `#![no_std]` (`alloc`) terminal renderer and retained Lipos `Node` widget (`TerminalView`) built on `cellos-vt`, `lipos`, `lipos-raster`, and `lipos-text`.

## License

MIT — see [LICENSE](LICENSE).
