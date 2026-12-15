# Rust Text Editor

A small, fast desktop text editor written in Rust with [egui]/[eframe] (glow/OpenGL backend)
and native file dialogs via [rfd].

## Features

- Multi-line editor with monospace font, line numbers (when word wrap is off) and cursor position
- Open / Save / Save As with native Windows file dialogs
- New file, drag & drop files onto the window
- Unsaved-changes protection (Save / Discard / Cancel) on New, Open, Quit and window close
- Word wrap toggle, dark/light mode, font size zoom
- Status bar with file path, line/column, line and character counts, modified marker

## Keyboard shortcuts

| Shortcut       | Action      |
| -------------- | ----------- |
| Ctrl+N         | New         |
| Ctrl+O         | Open        |
| Ctrl+S         | Save        |
| Ctrl+Shift+S   | Save As     |
| Ctrl++ / Ctrl+-| Zoom font   |
| Ctrl+0         | Reset zoom  |
| Ctrl+Z / Ctrl+Y| Undo / Redo |

## Build & run

```sh
cargo run --release
```

The release executable is at `target/release/rust-text-editor.exe`.

[egui]: https://github.com/emilk/egui
[eframe]: https://github.com/emilk/egui/tree/main/crates/eframe
[rfd]: https://github.com/PolyMeilex/rfd
