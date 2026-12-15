# Rust Text Editor

A small, fast desktop text editor written in Rust with [egui]/[eframe] (glow/OpenGL backend)
and native file dialogs via [rfd].

## Features

- Multi-line editor with monospace font, line numbers (when word wrap is off) and cursor position
- Open / Save / Save As with native Windows file dialogs
- New file, drag & drop files onto the window
- Unsaved-changes protection (Save / Discard / Cancel) on New, Open, Quit and window close
- Tab inserts spaces (configurable width, toggleable)
- Text encoding is detected and preserved: UTF-8, UTF-8 with BOM, UTF-16 LE / BE
- System font fallbacks, so Arabic, Chinese, Japanese, Korean and other non-Latin text renders
- Word wrap toggle, dark/light mode, font size zoom
- Status bar with file path, encoding, line/column, line and character counts, modified marker
- App icon for the window and the executable (`assets/icon.png` / `assets/icon.ico`)

## Keyboard shortcuts

| Shortcut        | Action      |
| --------------- | ----------- |
| Ctrl+N          | New         |
| Ctrl+O          | Open        |
| Ctrl+S          | Save        |
| Ctrl+Shift+S    | Save As     |
| Tab / Shift+Tab | Indent / unindent |
| Ctrl++ / Ctrl+- | Zoom font   |
| Ctrl+0          | Reset zoom  |
| Ctrl+Z / Ctrl+Y | Undo / Redo |

## Build & run

```sh
cargo run --release
```

The release executable is at `target/release/rust-text-editor.exe`.

To build, copy the executable to the project root and free the `target` folder in one go:

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
```

### Icon

The window/taskbar icon comes from `assets/icon.png` (square PNG, ideally 256×256 or
larger with transparency). The executable icon is `assets/icon.ico`, embedded via
`build.rs`. To regenerate both from a PNG:

```powershell
powershell -ExecutionPolicy Bypass -File assets\png_to_ico.ps1
cargo build --release
```

[egui]: https://github.com/emilk/egui
[eframe]: https://github.com/emilk/egui/tree/main/crates/eframe
[rfd]: https://github.com/PolyMeilex/rfd
