#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;
use egui::text::CharIndex;
use egui::{FontData, FontDefinitions, FontFamily, TextBuffer};

const APP_NAME: &str = "Rust Text Editor";

#[derive(Clone)]
enum PendingAction {
    New,
    Open,
    OpenPath(PathBuf),
    Quit,
}

/// Text encoding used by the file currently open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Encoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
}

impl Encoding {
    fn detect(bytes: &[u8]) -> Self {
        if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
            Self::Utf8Bom
        } else if bytes.starts_with(&[0xFF, 0xFE]) {
            Self::Utf16Le
        } else if bytes.starts_with(&[0xFE, 0xFF]) {
            Self::Utf16Be
        } else {
            Self::Utf8
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 BOM",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
        }
    }

    fn decode(self, bytes: &[u8]) -> String {
        match self {
            Self::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
            Self::Utf8Bom => String::from_utf8_lossy(&bytes[3..]).into_owned(),
            Self::Utf16Le => decode_utf16(&bytes[2..], u16::from_le_bytes),
            Self::Utf16Be => decode_utf16(&bytes[2..], u16::from_be_bytes),
        }
    }

    fn encode(self, text: &str) -> Vec<u8> {
        match self {
            Self::Utf8 => text.as_bytes().to_vec(),
            Self::Utf8Bom => {
                let mut out = vec![0xEF, 0xBB, 0xBF];
                out.extend_from_slice(text.as_bytes());
                out
            }
            Self::Utf16Le => encode_utf16(text, [0xFF, 0xFE], u16::to_le_bytes),
            Self::Utf16Be => encode_utf16(text, [0xFE, 0xFF], u16::to_be_bytes),
        }
    }
}

fn decode_utf16(bytes: &[u8], to_u16: fn([u8; 2]) -> u16) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|chunk| to_u16([chunk[0], chunk[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

fn encode_utf16(text: &str, bom: [u8; 2], to_bytes: fn(u16) -> [u8; 2]) -> Vec<u8> {
    let mut out = bom.to_vec();
    for unit in text.encode_utf16() {
        out.extend_from_slice(&to_bytes(unit));
    }
    out
}

/// Wraps the editor text so a pressed TAB can be inserted as spaces instead of `'\t'`.
struct TabBuffer<'a> {
    inner: &'a mut String,
    tab_width: usize,
    spaces: bool,
}

impl TextBuffer for TabBuffer<'_> {
    fn is_mutable(&self) -> bool {
        true
    }

    fn as_str(&self) -> &str {
        self.inner.as_str()
    }

    fn insert_text(&mut self, text: &str, char_index: CharIndex) -> usize {
        if self.spaces && text.contains('\t') {
            let expanded = text.replace('\t', &" ".repeat(self.tab_width));
            self.inner.insert_text(&expanded, char_index)
        } else {
            self.inner.insert_text(text, char_index)
        }
    }

    fn delete_char_range(&mut self, char_range: Range<CharIndex>) {
        self.inner.delete_char_range(char_range);
    }

    fn type_id(&self) -> std::any::TypeId {
        std::any::TypeId::of::<TabBuffer<'static>>()
    }
}

struct TextEditorApp {
    text: String,
    path: Option<PathBuf>,
    saved_text: String,
    encoding: Encoding,
    dark: bool,
    wrap: bool,
    tab_spaces: bool,
    tab_width: usize,
    font_size: f32,
    pending: Option<PendingAction>,
    allow_close: bool,
    status: Option<(String, f64)>,
    line: usize,
    column: usize,
    last_title: String,
}

impl TextEditorApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        install_system_fonts(&cc.egui_ctx);
        Self {
            text: String::new(),
            path: None,
            saved_text: String::new(),
            encoding: Encoding::Utf8,
            dark: true,
            wrap: true,
            tab_spaces: true,
            tab_width: 4,
            font_size: 15.0,
            pending: None,
            allow_close: false,
            status: None,
            line: 1,
            column: 1,
            last_title: String::new(),
        }
    }

    fn is_modified(&self) -> bool {
        self.text != self.saved_text
    }

    fn file_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".to_owned())
    }

    fn set_status(&mut self, ctx: &egui::Context, message: impl Into<String>) {
        let now = ctx.input(|i| i.time);
        self.status = Some((message.into(), now + 4.0));
    }

    fn read_file(&mut self, ctx: &egui::Context, path: PathBuf) {
        match std::fs::read(&path) {
            Ok(bytes) => {
                self.encoding = Encoding::detect(&bytes);
                self.text = self.encoding.decode(&bytes);
                self.saved_text = self.text.clone();
                self.path = Some(path.clone());
                self.set_status(
                    ctx,
                    format!("Opened {} ({})", path.display(), self.encoding.label()),
                );
            }
            Err(err) => self.set_status(ctx, format!("Open failed: {err}")),
        }
    }

    fn save_to(&mut self, ctx: &egui::Context, path: PathBuf) -> bool {
        match std::fs::write(&path, self.encoding.encode(&self.text)) {
            Ok(()) => {
                self.set_status(ctx, format!("Saved {}", path.display()));
                self.path = Some(path);
                self.saved_text = self.text.clone();
                true
            }
            Err(err) => {
                self.set_status(ctx, format!("Save failed: {err}"));
                false
            }
        }
    }

    fn save_as(&mut self, ctx: &egui::Context) -> bool {
        let mut dialog = rfd::FileDialog::new().add_filter(
            "Text files",
            &[
                "txt", "md", "rs", "toml", "json", "log", "ini", "csv", "py", "js", "ts", "html",
                "css", "c", "cpp", "h", "hpp", "go", "java", "sh", "bat", "ps1", "xml", "yaml",
                "yml",
            ],
        );
        if let Some(parent) = self.path.as_ref().and_then(|p| p.parent()) {
            dialog = dialog.set_directory(parent);
        }
        dialog = dialog.set_file_name(self.file_name());
        match dialog.save_file() {
            Some(path) => self.save_to(ctx, path),
            None => false,
        }
    }

    fn save(&mut self, ctx: &egui::Context) -> bool {
        match self.path.clone() {
            Some(path) => self.save_to(ctx, path),
            None => self.save_as(ctx),
        }
    }

    fn open_dialog(&mut self, ctx: &egui::Context) {
        let file = rfd::FileDialog::new()
            .add_filter(
                "Text files",
                &["txt", "md", "rs", "toml", "json", "log", "ini", "csv"],
            )
            .pick_file();
        if let Some(path) = file {
            self.read_file(ctx, path);
        }
    }

    fn proceed(&mut self, ctx: &egui::Context, action: PendingAction) {
        self.pending = None;
        match action {
            PendingAction::New => {
                self.text.clear();
                self.saved_text.clear();
                self.path = None;
                self.encoding = Encoding::Utf8;
            }
            PendingAction::Open => self.open_dialog(ctx),
            PendingAction::OpenPath(path) => self.read_file(ctx, path),
            PendingAction::Quit => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn request_action(&mut self, ctx: &egui::Context, action: PendingAction) {
        if self.is_modified() && self.pending.is_none() {
            self.pending = Some(action);
        } else if self.pending.is_none() {
            self.proceed(ctx, action);
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};

        let mut action: Option<PendingAction> = None;
        let mut save = false;
        let mut save_as = false;
        let mut zoom = 0.0;

        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::COMMAND, Key::N) {
                action = Some(PendingAction::New);
            }
            if i.consume_key(Modifiers::COMMAND, Key::O) {
                action = Some(PendingAction::Open);
            }
            if i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::S) {
                save_as = true;
            } else if i.consume_key(Modifiers::COMMAND, Key::S) {
                save = true;
            }
            if i.consume_key(Modifiers::COMMAND, Key::Plus)
                || i.consume_key(Modifiers::COMMAND, Key::Equals)
            {
                zoom = 1.0;
            }
            if i.consume_key(Modifiers::COMMAND, Key::Minus) {
                zoom = -1.0;
            }
            if i.consume_key(Modifiers::COMMAND, Key::Num0) {
                zoom = f32::NEG_INFINITY;
            }
        });

        if save_as {
            self.save_as(ctx);
        } else if save {
            self.save(ctx);
        }
        if zoom != 0.0 {
            if zoom.is_infinite() {
                self.font_size = 15.0;
            } else {
                self.font_size = (self.font_size + zoom).clamp(8.0, 48.0);
            }
        }
        if let Some(action) = action {
            self.request_action(ctx, action);
        }
    }

    fn menu_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui
                    .add(egui::Button::new("New").shortcut_text("Ctrl+N"))
                    .clicked()
                {
                    ui.close();
                    self.request_action(ctx, PendingAction::New);
                }
                if ui
                    .add(egui::Button::new("Open...").shortcut_text("Ctrl+O"))
                    .clicked()
                {
                    ui.close();
                    self.request_action(ctx, PendingAction::Open);
                }
                ui.separator();
                if ui
                    .add(egui::Button::new("Save").shortcut_text("Ctrl+S"))
                    .clicked()
                {
                    ui.close();
                    self.save(ctx);
                }
                if ui
                    .add(egui::Button::new("Save As...").shortcut_text("Ctrl+Shift+S"))
                    .clicked()
                {
                    ui.close();
                    self.save_as(ctx);
                }
                ui.separator();
                if ui.button("Quit").clicked() {
                    ui.close();
                    self.request_action(ctx, PendingAction::Quit);
                }
            });
            ui.menu_button("View", |ui| {
                ui.checkbox(&mut self.dark, "Dark mode");
                ui.checkbox(&mut self.wrap, "Word wrap");
                ui.separator();
                ui.checkbox(&mut self.tab_spaces, "Tab inserts spaces");
                ui.horizontal(|ui| {
                    ui.label("Tab width");
                    if ui.small_button("-").clicked() {
                        self.tab_width = self.tab_width.saturating_sub(1).max(1);
                    }
                    ui.monospace(self.tab_width.to_string());
                    if ui.small_button("+").clicked() {
                        self.tab_width = (self.tab_width + 1).min(16);
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Font size");
                    if ui.small_button("-").clicked() {
                        self.font_size = (self.font_size - 1.0).clamp(8.0, 48.0);
                    }
                    ui.monospace(format!("{:.0}", self.font_size));
                    if ui.small_button("+").clicked() {
                        self.font_size = (self.font_size + 1.0).clamp(8.0, 48.0);
                    }
                    if ui.small_button("Reset").clicked() {
                        self.font_size = 15.0;
                    }
                });
            });
            ui.separator();
            ui.label(format!(
                "{}{}",
                if self.is_modified() { "● " } else { "" },
                self.file_name()
            ));
        });
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        let rows = self.text.split('\n').count().max(1);
        let longest = self
            .text
            .split('\n')
            .max_by_key(|line| line.chars().count())
            .unwrap_or("")
            .to_owned();
        let text_width = ui
            .painter()
            .layout_no_wrap(
                longest,
                egui::FontId::monospace(self.font_size),
                egui::Color32::WHITE,
            )
            .size()
            .x;

        let scroll = if self.wrap {
            egui::ScrollArea::vertical()
        } else {
            egui::ScrollArea::both()
        };

        scroll.auto_shrink([false, false]).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                if !self.wrap {
                    let width = rows.to_string().len();
                    let numbers: Vec<String> = (1..=rows).map(|n| format!("{n:>width$}")).collect();
                    let gutter = egui::RichText::new(numbers.join("\n"))
                        .font(egui::FontId::monospace(self.font_size))
                        .color(ui.visuals().weak_text_color());
                    ui.add(egui::Label::new(gutter).selectable(false));
                    ui.add_space(4.0);
                }

                let desired_width = if self.wrap {
                    ui.available_width()
                } else {
                    (text_width + 32.0).max(ui.available_width())
                };

                let mut buffer = TabBuffer {
                    inner: &mut self.text,
                    tab_width: self.tab_width,
                    spaces: self.tab_spaces,
                };
                let output = egui::TextEdit::multiline(&mut buffer)
                    .code_editor()
                    .margin(egui::Margin::ZERO)
                    .desired_width(desired_width)
                    .desired_rows(rows)
                    .lock_focus(true)
                    .id_salt("editor")
                    .show(ui);

                if let Some(range) = output.cursor_range {
                    let before: String = self.text.chars().take(range.primary.index.0).collect();
                    self.line = before.matches('\n').count() + 1;
                    self.column = before
                        .rsplit('\n')
                        .next()
                        .map_or(1, |s| s.chars().count() + 1);
                }
            });
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some((message, _)) = &self.status {
                ui.label(egui::RichText::new(message).small());
            } else if let Some(path) = &self.path {
                ui.label(egui::RichText::new(path.display().to_string()).small());
            } else {
                ui.label(egui::RichText::new("Untitled").small());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(self.encoding.label()).small());
                ui.separator();
                ui.label(
                    egui::RichText::new(format!("Ln {}, Col {}", self.line, self.column)).small(),
                );
                ui.separator();
                ui.label(
                    egui::RichText::new(format!("{} chars", self.text.chars().count())).small(),
                );
                ui.separator();
                ui.label(
                    egui::RichText::new(format!("{} lines", self.text.split('\n').count())).small(),
                );
                if self.is_modified() {
                    ui.separator();
                    ui.label(
                        egui::RichText::new("modified")
                            .small()
                            .color(ui.visuals().warn_fg_color),
                    );
                }
            });
        });
    }

    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(action) = self.pending.clone() else {
            return;
        };

        let mut choice: Option<u8> = None;
        egui::Window::new("Unsaved changes")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(format!(
                    "Save changes to \"{}\" before continuing?",
                    self.file_name()
                ));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        choice = Some(0);
                    }
                    if ui.button("Discard").clicked() {
                        choice = Some(1);
                    }
                    if ui.button("Cancel").clicked() {
                        choice = Some(2);
                    }
                });
            });

        match choice {
            Some(0) => {
                if self.save(ctx) {
                    self.proceed(ctx, action);
                }
            }
            Some(1) => self.proceed(ctx, action),
            Some(2) => self.pending = None,
            _ => {}
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Option<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .next()
        });
        if let Some(path) = dropped {
            self.request_action(ctx, PendingAction::OpenPath(path));
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let title = format!(
            "{}{} - {}",
            if self.is_modified() { "*" } else { "" },
            self.file_name(),
            APP_NAME
        );
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }
}

impl eframe::App for TextEditorApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        if ctx.input(|i| i.viewport().close_requested())
            && self.is_modified()
            && !self.allow_close
            && self.pending.is_none()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.pending = Some(PendingAction::Quit);
        }

        let now = ctx.input(|i| i.time);
        if let Some((_, deadline)) = &self.status {
            if now > *deadline {
                self.status = None;
            }
        }

        ctx.set_visuals(if self.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        });
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            ctx.style_mut_of(theme, |style| {
                style.text_styles.insert(
                    egui::TextStyle::Monospace,
                    egui::FontId::monospace(self.font_size),
                );
                style
                    .text_styles
                    .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
                style
                    .text_styles
                    .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
                style
                    .text_styles
                    .insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
            });
        }

        self.shortcuts(ctx);
        self.handle_dropped_files(ctx);

        egui::Panel::top("menu_bar").show(ui, |ui| {
            self.menu_bar(ctx, ui);
        });

        egui::Panel::bottom("status_bar").show(ui, |ui| {
            self.status_bar(ui);
        });

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::same(6)))
            .show(ui, |ui| {
                self.editor(ui);
            });

        self.confirm_dialog(ctx);
        self.update_title(ctx);
    }
}

/// Add Windows system fonts as fallbacks so non-Latin text (Arabic, CJK, …) renders.
fn install_system_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let fonts_dir = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts");
    let candidates = [
        ("segoeui.ttf", 0u32),
        ("msyh.ttc", 0),
        ("malgun.ttf", 0),
        ("YuGothM.ttc", 0),
    ];
    let mut loaded = Vec::new();
    for (file, index) in candidates {
        let Ok(bytes) = std::fs::read(fonts_dir.join(file)) else {
            continue;
        };
        let name = file.to_owned();
        let blob: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(bytes);
        fonts
            .font_data
            .insert(name.clone(), Arc::new(FontData::from_blob(blob, index)));
        loaded.push(name);
    }
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .extend(loaded.iter().cloned());
    }
    ctx.set_fonts(fonts);
}

fn load_icon() -> Option<egui::IconData> {
    let image = image::load_from_memory(include_bytes!("../assets/icon.png")).ok()?;
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some(egui::IconData {
        rgba: rgba.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1100.0, 720.0])
        .with_min_inner_size([480.0, 320.0])
        .with_title(APP_NAME);
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| Ok(Box::new(TextEditorApp::new(cc)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoding_round_trip() {
        let text = "hello\r\nمرحبا שלום 你好 한국어 こんにちは 🦀";
        for encoding in [
            Encoding::Utf8,
            Encoding::Utf8Bom,
            Encoding::Utf16Le,
            Encoding::Utf16Be,
        ] {
            let bytes = encoding.encode(text);
            assert_eq!(Encoding::detect(&bytes), encoding);
            assert_eq!(encoding.decode(&bytes), text);
        }
    }

    #[test]
    fn tab_buffer_expands_tabs() {
        let mut text = String::from("ab");
        {
            let mut buffer = TabBuffer {
                inner: &mut text,
                tab_width: 4,
                spaces: true,
            };
            let inserted = buffer.insert_text("\t", CharIndex(1));
            assert_eq!(inserted, 4);
        }
        assert_eq!(text, "a    b");
    }
}
