# Rust Text Editor

A small, fast desktop text editor written in Rust with [egui]/[eframe] (glow/OpenGL backend)
and native file dialogs via [rfd].

## Features

- Multi-line editor with monospace font, line numbers (when word wrap is off) and cursor position
- **Multiple tabs** - several documents open at once, each keeping its own text, cursor and undo state
- **Find & Replace** - case-sensitive and whole-word matching, next/previous, replace, replace all
- **Recent files** - quick access from the File menu
- **Go to line** - jump straight to a line
- **File change detection** - warns when the file changed on disk, with Reload / Ignore
- **Auto-indentation** - Enter keeps the current line's indentation
- Open / Save / Save As with native Windows file dialogs, drag & drop, unsaved-changes protection
- Tab inserts spaces (configurable width, toggleable)
- Text encoding is detected and preserved: UTF-8, UTF-8 with BOM, UTF-16 LE / BE (with or without BOM)
- System font fallbacks, so Arabic, Chinese, Japanese, Korean and other non-Latin text renders
- Robust file handling: binary-file detection, permission errors, large-file warning, invalid UTF-8
- Word wrap toggle, dark/light mode, font size zoom
- **Settings persistence** - theme, fonts, indentation and window size in `%APPDATA%\rust-text-editor\settings.json`
- Status bar with file path, encoding, line/column, line and character counts, modified marker

## Keyboard shortcuts

| Shortcut          | Action            |
| ----------------- | ----------------- |
| Ctrl+N            | New tab           |
| Ctrl+O            | Open              |
| Ctrl+S            | Save              |
| Ctrl+Shift+S      | Save As           |
| Ctrl+W            | Close tab         |
| Ctrl+Tab / Ctrl+Shift+Tab | Next / previous tab |
| Ctrl+F            | Find              |
| Ctrl+H            | Find & replace    |
| Ctrl+G            | Go to line        |
| Enter / Shift+Enter | Next / previous match (in find bar) |
| Tab / Shift+Tab   | Indent / unindent |
| Ctrl++ / Ctrl+-   | Zoom font         |
| Ctrl+0            | Reset zoom        |
| Ctrl+Z / Ctrl+Y   | Undo / Redo       |

## Build & run

```sh
cargo run --release
```

Run the tests with:

```sh
cargo test
```

To build, copy the executable to the project root and free the `target` folder in one go:

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
```

The latest executable then sits at `rust-text-editor.exe` in the project root.

### Icon

The window/taskbar icon comes from `assets/icon.png` (square PNG, ideally 256×256 or
larger with transparency). The executable icon is `assets/icon.ico`, embedded via
`build.rs`. To regenerate the ICO from the PNG:

```powershell
powershell -ExecutionPolicy Bypass -File assets\png_to_ico.ps1
```

[egui]: https://github.com/emilk/egui
[eframe]: https://github.com/emilk/egui/tree/main/crates/eframe
[rfd]: https://github.com/PolyMeilex/rfd
