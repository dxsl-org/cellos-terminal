# cellos-vt

Pure Safe-Rust `#![no_std]` (`#![forbid(unsafe_code)]`) VT100/ANSI terminal emulator core (`cellos-vt1`).

## Features

- `TerminalGrid`: bounded cell grid with scrollback, alternate screen (`?1049`), bracketed paste (`?2004`), cursor visibility (`?25`), wide East Asian characters, and combining marks.
- `ByteSink`: streaming UTF-8 + CSI/OSC/ESC state machine.
- `selection`: mouse-drag text selection (`Geometry`, `Selection`, `Selector`).

## License

MIT
