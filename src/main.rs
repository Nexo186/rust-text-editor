#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod document;
mod find;
mod settings;

use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;
use egui::text::{CCursor, CCursorRange, CharIndex};
use egui::{FontData, FontDefinitions, FontFamily, TextBuffer};

use document::Document;
use find::FindState;
use settings::Settings;

const APP_NAME: &str = "Rust Text Editor";
/// Files larger than this still open, but the user is warned.
const LARGE_FILE: usize = 10 * 1024 * 1024;

#[derive(Clone)]
enum PendingAction {
    New,
    Open,
    OpenPath(PathBuf),
    CloseDoc(usize),
    Quit,
}

/// Wraps the editor text so TAB can insert spaces and Enter can keep indentation.
struct TabBuffer<'a> {
    inner: &'a mut String,
    tab_width: usize,
    spaces: bool,
    auto_indent: bool,
}

impl TextBuffer for TabBuffer<'_> {
    fn is_mutable(&self) -> bool {
        true
    }

    fn as_str(&self) -> &str {
        self.inner.as_str()
    }

    fn insert_text(&mut self, text: &str, char_index: CharIndex) -> usize {
        if text == "\n" && self.auto_indent {
            let indent = document::line_indent_at(self.inner, char_index.0);
            let insert = format!("\n{indent}");
            return self.inner.insert_text(&insert, char_index);
        }
        if self.spaces && text.contains('\t') {
            let expanded = text.replace('\t', &" ".repeat(self.tab_width));
            return self.inner.insert_text(&expanded, char_index);
        }
        self.inner.insert_text(text, char_index)
    }

    fn delete_char_range(&mut self, char_range: Range<CharIndex>) {
        self.inner.delete_char_range(char_range);
    }

    fn type_id(&self) -> std::any::TypeId {
        std::any::TypeId::of::<TabBuffer<'static>>()
    }
}

/// Identifies the text/query/options a match list was computed from.
#[derive(Clone, PartialEq)]
struct FindKey {
    doc_id: u64,
    revision: u64,
    query: String,
    case_sensitive: bool,
    whole_word: bool,
}

struct TextEditorApp {
    docs: Vec<Document>,
    active: usize,
    next_id: u64,
    settings: Settings,
    find: FindState,
    find_key: Option<FindKey>,
    text_revision: u64,
    pending: Option<PendingAction>,
    confirming: Option<usize>,
    allow_close: bool,
    status: Option<(String, f64)>,
    binary_prompt: Option<PathBuf>,
    goto_open: bool,
    goto_input: String,
    goto_focus: bool,
    pending_selection: Option<(usize, usize)>,
    find_focus: bool,
    editor_focus: bool,
    last_title: String,
    last_disk_check: f64,
}

impl TextEditorApp {
    fn new(cc: &eframe::CreationContext<'_>, settings: Settings) -> Self {
        cc.egui_ctx.set_visuals(if settings.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        });
        install_system_fonts(&cc.egui_ctx);
        Self {
            docs: vec![Document::untitled(0)],
            active: 0,
            next_id: 1,
            settings,
            find: FindState::default(),
            find_key: None,
            text_revision: 0,
            pending: None,
            confirming: None,
            allow_close: false,
            status: None,
            binary_prompt: None,
            goto_open: false,
            goto_input: String::new(),
            goto_focus: false,
            pending_selection: None,
            find_focus: false,
            editor_focus: false,
            last_title: String::new(),
            last_disk_check: 0.0,
        }
    }

    fn set_status(&mut self, ctx: &egui::Context, message: impl Into<String>) {
        let now = ctx.input(|i| i.time);
        self.status = Some((message.into(), now + 5.0));
    }

    // -----------------------------------------------------------------------
    // Documents and tabs

    fn new_document(&mut self) {
        let id = self.next_id;
        self.next_id += 1;
        self.docs.push(Document::untitled(id));
        self.active = self.docs.len() - 1;
        self.editor_focus = true;
    }

    fn close_doc(&mut self, index: usize) {
        if index >= self.docs.len() {
            return;
        }
        self.docs.remove(index);
        if self.docs.is_empty() {
            self.new_document();
        } else if self.active > index || self.active >= self.docs.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.text_revision += 1;
    }

    fn open_dialog(&mut self, ctx: &egui::Context) {
        let file = rfd::FileDialog::new()
            .add_filter(
                "Text files",
                &["txt", "md", "rs", "toml", "json", "log", "ini", "csv"],
            )
            .pick_file();
        if let Some(path) = file {
            self.open_path(ctx, path);
        }
    }

    fn open_path(&mut self, ctx: &egui::Context, path: PathBuf) {
        if let Some(index) = self
            .docs
            .iter()
            .position(|doc| doc.path.as_deref() == Some(path.as_path()))
        {
            self.active = index;
            return;
        }
        match std::fs::read(&path) {
            Ok(bytes) => {
                if document::looks_binary(&bytes) {
                    self.binary_prompt = Some(path);
                } else {
                    self.load_document(ctx, path, bytes);
                }
            }
            Err(err) => self.set_status(ctx, format!("Open failed: {err}")),
        }
    }

    fn load_document(&mut self, ctx: &egui::Context, path: PathBuf, bytes: Vec<u8>) {
        let id = self.next_id;
        self.next_id += 1;
        let doc = Document::from_bytes(id, path.clone(), &bytes);
        let mut message = format!("Opened {} ({})", path.display(), doc.encoding.label());
        if doc.lossy {
            message.push_str(" - invalid characters were replaced");
        }
        if bytes.len() > LARGE_FILE {
            message.push_str(&format!(
                " - large file ({} MB), editing may be slow",
                bytes.len() / (1024 * 1024)
            ));
        }
        self.docs.push(doc);
        self.active = self.docs.len() - 1;
        self.text_revision += 1;
        self.settings.push_recent(&path);
        self.settings.save();
        self.set_status(ctx, message);
    }

    fn note_saved(&mut self, ctx: &egui::Context, index: usize, name: &str) {
        if let Some(path) = self.docs[index].path.clone() {
            self.settings.push_recent(&path);
            self.settings.save();
        }
        self.set_status(ctx, format!("Saved {name}"));
    }

    fn save_doc(&mut self, ctx: &egui::Context, index: usize) -> bool {
        if index >= self.docs.len() {
            return true;
        }
        let name = self.docs[index].file_name();
        match self.docs[index].save() {
            Ok(true) => {
                self.note_saved(ctx, index, &name);
                true
            }
            Ok(false) => false,
            Err(err) => {
                self.set_status(ctx, err);
                false
            }
        }
    }

    fn save_as_doc(&mut self, ctx: &egui::Context, index: usize) {
        if index >= self.docs.len() {
            return;
        }
        let name = self.docs[index].file_name();
        match self.docs[index].save_as() {
            Ok(true) => self.note_saved(ctx, index, &name),
            Ok(false) => {}
            Err(err) => self.set_status(ctx, err),
        }
    }

    // -----------------------------------------------------------------------
    // Actions with unsaved-changes protection

    fn request_action(&mut self, ctx: &egui::Context, action: PendingAction) {
        if self.pending.is_some() {
            return;
        }
        let doc = match &action {
            PendingAction::CloseDoc(index) => Some(*index),
            PendingAction::Quit => self.docs.iter().position(|doc| doc.is_modified()),
            PendingAction::New | PendingAction::Open | PendingAction::OpenPath(_) => {
                if self.docs[self.active].is_modified() {
                    Some(self.active)
                } else {
                    None
                }
            }
        };
        match doc {
            Some(index) => {
                self.pending = Some(action);
                self.confirming = Some(index);
            }
            None => self.proceed(ctx, action),
        }
    }

    fn proceed(&mut self, ctx: &egui::Context, action: PendingAction) {
        self.pending = None;
        self.confirming = None;
        match action {
            PendingAction::New => self.new_document(),
            PendingAction::Open => self.open_dialog(ctx),
            PendingAction::OpenPath(path) => self.open_path(ctx, path),
            PendingAction::CloseDoc(index) => self.close_doc(index),
            PendingAction::Quit => {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn resolve_pending(&mut self, ctx: &egui::Context, action: PendingAction) {
        match action {
            PendingAction::Quit => {
                if let Some(index) = self.docs.iter().position(|doc| doc.is_modified()) {
                    self.confirming = Some(index);
                    self.pending = Some(PendingAction::Quit);
                } else {
                    self.proceed(ctx, PendingAction::Quit);
                }
            }
            other => self.proceed(ctx, other),
        }
    }

    // -----------------------------------------------------------------------
    // Find & replace

    fn open_find(&mut self, replace: bool) {
        self.find.open = true;
        if replace {
            self.find.replace_open = true;
        }
        self.find_focus = true;
    }

    /// Recompute matches when the document, text or query changed.
    /// Returns true when the matches were reset (query/options/document changed).
    fn update_find(&mut self) -> bool {
        if !self.find.open {
            return false;
        }
        let key = FindKey {
            doc_id: self.docs[self.active].id,
            revision: self.text_revision,
            query: self.find.query.clone(),
            case_sensitive: self.find.case_sensitive,
            whole_word: self.find.whole_word,
        };
        if self.find_key.as_ref() == Some(&key) {
            return false;
        }
        let reset = match &self.find_key {
            Some(prev) => {
                prev.query != key.query
                    || prev.case_sensitive != key.case_sensitive
                    || prev.whole_word != key.whole_word
                    || prev.doc_id != key.doc_id
            }
            None => true,
        };
        self.find.matches = find::find_matches(
            &self.docs[self.active].text,
            &key.query,
            key.case_sensitive,
            key.whole_word,
        );
        if reset {
            self.find.current = 0;
        } else {
            self.find.current = self.find.current.min(self.find.matches.len().saturating_sub(1));
        }
        self.find_key = Some(key);
        if reset && !self.find.matches.is_empty() {
            self.select_current_match();
        }
        true
    }

    fn select_current_match(&mut self) {
        if let Some(&start) = self.find.matches.get(self.find.current) {
            let len = self.find.query.chars().count();
            self.pending_selection = Some((start, start + len));
        }
    }

    fn find_step(&mut self, forward: bool) {
        self.update_find();
        if self.find.matches.is_empty() {
            return;
        }
        let len = self.find.matches.len();
        if forward {
            self.find.current = (self.find.current + 1) % len;
        } else {
            self.find.current = (self.find.current + len - 1) % len;
        }
        self.select_current_match();
    }

    fn replace_current(&mut self) {
        self.update_find();
        let Some(&start) = self.find.matches.get(self.find.current) else {
            return;
        };
        let query_len = self.find.query.chars().count();
        let replacement = self.find.replacement.clone();
        let text = &mut self.docs[self.active].text;
        let begin = document::char_to_byte(text, start);
        let end = document::char_to_byte(text, start + query_len);
        text.replace_range(begin..end, &replacement);
        self.text_revision += 1;
        self.update_find();
        self.select_current_match();
    }

    fn replace_all_matches(&mut self) -> usize {
        self.update_find();
        let count = self.find.matches.len();
        if count == 0 {
            return 0;
        }
        let query_len = self.find.query.chars().count();
        let replacement = self.find.replacement.clone();
        let matches = self.find.matches.clone();
        find::replace_all(
            &mut self.docs[self.active].text,
            &matches,
            query_len,
            &replacement,
        );
        self.text_revision += 1;
        self.update_find();
        count
    }

    // -----------------------------------------------------------------------
    // Keyboard shortcuts

    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};

        let mut action: Option<PendingAction> = None;
        let mut open_find = false;
        let mut open_replace = false;
        let mut open_goto = false;
        let mut save = false;
        let mut save_as = false;
        let mut zoom = 0.0;
        let mut cycle: i32 = 0;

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
            if i.consume_key(Modifiers::COMMAND, Key::F) {
                open_find = true;
            }
            if i.consume_key(Modifiers::COMMAND, Key::H) {
                open_replace = true;
            }
            if i.consume_key(Modifiers::COMMAND, Key::G) {
                open_goto = true;
            }
            if i.consume_key(Modifiers::COMMAND, Key::W) {
                action = Some(PendingAction::CloseDoc(usize::MAX));
            }
            if i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Tab) {
                cycle = -1;
            } else if i.consume_key(Modifiers::COMMAND, Key::Tab) {
                cycle = 1;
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

        if let Some(mut action) = action {
            if let PendingAction::CloseDoc(index) = action {
                action = PendingAction::CloseDoc(if index == usize::MAX {
                    self.active
                } else {
                    index
                });
            }
            self.request_action(ctx, action);
        }
        if save_as {
            let active = self.active;
            self.save_as_doc(ctx, active);
        } else if save {
            let active = self.active;
            self.save_doc(ctx, active);
        }
        if open_find {
            self.open_find(false);
        }
        if open_replace {
            self.open_find(true);
        }
        if open_goto {
            self.open_goto();
        }
        if cycle != 0 && self.docs.len() > 1 {
            let len = self.docs.len();
            self.active = if cycle > 0 {
                (self.active + 1) % len
            } else {
                (self.active + len - 1) % len
            };
        }
        if zoom != 0.0 {
            if zoom.is_infinite() {
                self.settings.font_size = 15.0;
            } else {
                self.settings.font_size = (self.settings.font_size + zoom).clamp(8.0, 48.0);
            }
        }
    }

    fn open_goto(&mut self) {
        self.goto_open = true;
        self.goto_focus = true;
        self.goto_input.clear();
    }

    // -----------------------------------------------------------------------
    // UI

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
                ui.menu_button("Recent files", |ui| {
                    let mut chosen = None;
                    if self.settings.recent_files.is_empty() {
                        ui.weak("No recent files");
                    }
                    for path in &self.settings.recent_files {
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.display().to_string());
                        if ui
                            .button(name)
                            .on_hover_text(path.display().to_string())
                            .clicked()
                        {
                            chosen = Some(path.clone());
                            ui.close();
                        }
                    }
                    if let Some(path) = chosen {
                        self.request_action(ctx, PendingAction::OpenPath(path));
                    }
                });
                ui.separator();
                if ui
                    .add(egui::Button::new("Save").shortcut_text("Ctrl+S"))
                    .clicked()
                {
                    ui.close();
                    let active = self.active;
                    self.save_doc(ctx, active);
                }
                if ui
                    .add(egui::Button::new("Save As...").shortcut_text("Ctrl+Shift+S"))
                    .clicked()
                {
                    ui.close();
                    let active = self.active;
                    self.save_as_doc(ctx, active);
                }
                ui.separator();
                if ui
                    .add(egui::Button::new("Close tab").shortcut_text("Ctrl+W"))
                    .clicked()
                {
                    ui.close();
                    self.request_action(ctx, PendingAction::CloseDoc(self.active));
                }
                if ui.button("Quit").clicked() {
                    ui.close();
                    self.request_action(ctx, PendingAction::Quit);
                }
            });

            ui.menu_button("Edit", |ui| {
                if ui
                    .add(egui::Button::new("Find").shortcut_text("Ctrl+F"))
                    .clicked()
                {
                    ui.close();
                    self.open_find(false);
                }
                if ui
                    .add(egui::Button::new("Replace").shortcut_text("Ctrl+H"))
                    .clicked()
                {
                    ui.close();
                    self.open_find(true);
                }
                if ui
                    .add(egui::Button::new("Go to line...").shortcut_text("Ctrl+G"))
                    .clicked()
                {
                    ui.close();
                    self.open_goto();
                }
            });

            ui.menu_button("View", |ui| {
                ui.checkbox(&mut self.settings.dark, "Dark mode");
                ui.checkbox(&mut self.settings.wrap, "Word wrap");
                ui.separator();
                ui.checkbox(&mut self.settings.tab_spaces, "Tab inserts spaces");
                ui.checkbox(&mut self.settings.auto_indent, "Auto-indent");
                ui.horizontal(|ui| {
                    ui.label("Tab width");
                    if ui.small_button("-").clicked() {
                        self.settings.tab_width = self.settings.tab_width.saturating_sub(1).max(1);
                    }
                    ui.monospace(self.settings.tab_width.to_string());
                    if ui.small_button("+").clicked() {
                        self.settings.tab_width = (self.settings.tab_width + 1).min(16);
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Font size");
                    if ui.small_button("-").clicked() {
                        self.settings.font_size = (self.settings.font_size - 1.0).clamp(8.0, 48.0);
                    }
                    ui.monospace(format!("{:.0}", self.settings.font_size));
                    if ui.small_button("+").clicked() {
                        self.settings.font_size = (self.settings.font_size + 1.0).clamp(8.0, 48.0);
                    }
                    if ui.small_button("Reset").clicked() {
                        self.settings.font_size = 15.0;
                    }
                });
            });

            ui.separator();
            ui.label(format!(
                "{}{}",
                if self.docs[self.active].is_modified() {
                    "● "
                } else {
                    ""
                },
                self.docs[self.active].file_name()
            ));
        });
    }

    fn tabs_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            egui::ScrollArea::horizontal()
                .id_salt("tabs-scroll")
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let mut activate = None;
                        let mut close = None;
                        for index in 0..self.docs.len() {
                            let name = self.docs[index].file_name();
                            let modified = self.docs[index].is_modified();
                            let label = format!("{}{}", if modified { "● " } else { "" }, name);
                            if ui
                                .selectable_label(index == self.active, label)
                                .on_hover_text(
                                    self.docs[index]
                                        .path
                                        .as_ref()
                                        .map(|p| p.display().to_string())
                                        .unwrap_or_else(|| "Untitled".to_owned()),
                                )
                                .clicked()
                            {
                                activate = Some(index);
                            }
                            if self.docs.len() > 1 && ui.small_button("✕").clicked() {
                                close = Some(index);
                            }
                            ui.separator();
                        }
                        if let Some(index) = close {
                            self.request_action(ctx, PendingAction::CloseDoc(index));
                        } else if let Some(index) = activate {
                            self.active = index;
                        }
                        if ui
                            .button("+")
                            .on_hover_text("New tab (Ctrl+N)")
                            .clicked()
                        {
                            self.new_document();
                        }
                    });
                });
        });
    }

    fn find_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Find");
            let query = ui.add(
                egui::TextEdit::singleline(&mut self.find.query)
                    .desired_width(180.0)
                    .hint_text("search")
                    .id_salt("find-query"),
            );
            if self.find_focus {
                query.request_focus();
                self.find_focus = false;
            }
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            if enter && (query.has_focus() || query.lost_focus()) {
                let shift = ui.input(|i| i.modifiers.shift);
                self.find_step(!shift);
                query.request_focus();
            }
            if query.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.find.open = false;
                self.editor_focus = true;
            }
            ui.checkbox(&mut self.find.case_sensitive, "Aa")
                .on_hover_text("Case sensitive");
            ui.checkbox(&mut self.find.whole_word, "ab")
                .on_hover_text("Whole word");
            let counter = if self.find.query.is_empty() {
                String::new()
            } else if self.find.matches.is_empty() {
                "0/0".to_owned()
            } else {
                format!("{}/{}", self.find.current + 1, self.find.matches.len())
            };
            ui.monospace(counter);
            if ui
                .small_button("◀")
                .on_hover_text("Previous (Shift+Enter)")
                .clicked()
            {
                self.find_step(false);
            }
            if ui
                .small_button("▶")
                .on_hover_text("Next (Enter)")
                .clicked()
            {
                self.find_step(true);
            }
            if self.find.replace_open {
                ui.separator();
                ui.label("Replace");
                ui.add(
                    egui::TextEdit::singleline(&mut self.find.replacement)
                        .desired_width(160.0)
                        .id_salt("find-replace"),
                );
                if ui.button("Replace").clicked() {
                    self.replace_current();
                }
                if ui.button("All").clicked() {
                    let count = self.replace_all_matches();
                    if count > 0 {
                        self.set_status(ctx, format!("Replaced {count} occurrence(s)"));
                    }
                }
            }
            if ui.button("✕").on_hover_text("Close (Esc)").clicked() {
                self.find.open = false;
                self.editor_focus = true;
            }
        });
    }

    fn file_changed_banner(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("This file changed on disk.")
                    .color(ui.visuals().warn_fg_color),
            );
            if ui.button("Reload").clicked() {
                match self.docs[self.active].reload() {
                    Ok(()) => {
                        self.text_revision += 1;
                        self.set_status(ctx, "Reloaded from disk");
                    }
                    Err(err) => self.set_status(ctx, err),
                }
            }
            if ui.button("Ignore").clicked() {
                self.docs[self.active].accept_disk_changes();
            }
        });
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        let doc_id = self.docs[self.active].id;
        let rows = self.docs[self.active].text.split('\n').count().max(1);
        let longest = self.docs[self.active]
            .text
            .split('\n')
            .max_by_key(|line| line.chars().count())
            .unwrap_or("")
            .to_owned();
        let font_size = self.settings.font_size;
        let wrap = self.settings.wrap;
        let text_width = ui
            .painter()
            .layout_no_wrap(
                longest,
                egui::FontId::monospace(font_size),
                egui::Color32::WHITE,
            )
            .size()
            .x;

        let scroll = if wrap {
            egui::ScrollArea::vertical()
        } else {
            egui::ScrollArea::both()
        };

        scroll.auto_shrink([false, false]).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                if !wrap {
                    let width = rows.to_string().len();
                    let numbers: Vec<String> = (1..=rows).map(|n| format!("{n:>width$}")).collect();
                    let gutter = egui::RichText::new(numbers.join("\n"))
                        .font(egui::FontId::monospace(font_size))
                        .color(ui.visuals().weak_text_color());
                    ui.add(egui::Label::new(gutter).selectable(false));
                    ui.add_space(4.0);
                }

                let desired_width = if wrap {
                    ui.available_width()
                } else {
                    (text_width + 32.0).max(ui.available_width())
                };

                let mut buffer = TabBuffer {
                    inner: &mut self.docs[self.active].text,
                    tab_width: self.settings.tab_width,
                    spaces: self.settings.tab_spaces,
                    auto_indent: self.settings.auto_indent,
                };
                let salt = format!("editor-{doc_id}");
                let output = egui::TextEdit::multiline(&mut buffer)
                    .code_editor()
                    .margin(egui::Margin::ZERO)
                    .desired_width(desired_width)
                    .desired_rows(rows)
                    .lock_focus(true)
                    .id_salt(salt)
                    .show(ui);

                if let Some(range) = output.cursor_range {
                    let (line, column) =
                        document::line_col(&self.docs[self.active].text, range.primary.index.0);
                    self.docs[self.active].line = line;
                    self.docs[self.active].column = column;
                }
                if output.response.changed() {
                    self.text_revision += 1;
                }
                if let Some((start, end)) = self.pending_selection.take() {
                    let mut state = output.state;
                    state.cursor.set_char_range(Some(CCursorRange::two(
                        CCursor::new(start),
                        CCursor::new(end),
                    )));
                    state.store(ui.ctx(), output.response.id);
                    output.response.request_focus();
                } else if self.editor_focus {
                    output.response.request_focus();
                    self.editor_focus = false;
                }
            });
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let doc = &self.docs[self.active];
        ui.horizontal(|ui| {
            if let Some((message, _)) = &self.status {
                ui.label(egui::RichText::new(message).small());
            } else if let Some(path) = &doc.path {
                ui.label(egui::RichText::new(path.display().to_string()).small());
            } else {
                ui.label(egui::RichText::new("Untitled").small());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(doc.encoding.label()).small());
                ui.separator();
                ui.label(
                    egui::RichText::new(format!("Ln {}, Col {}", doc.line, doc.column)).small(),
                );
                ui.separator();
                ui.label(
                    egui::RichText::new(format!("{} chars", doc.text.chars().count())).small(),
                );
                ui.separator();
                ui.label(
                    egui::RichText::new(format!("{} lines", document::line_count(&doc.text)))
                        .small(),
                );
                if doc.is_modified() {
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
        let Some(index) = self.confirming else {
            return;
        };
        if index >= self.docs.len() {
            self.pending = None;
            self.confirming = None;
            return;
        }

        let name = self.docs[index].file_name();
        let mut choice: Option<u8> = None;
        egui::Window::new("Unsaved changes")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(format!(
                    "Save changes to \"{name}\" before continuing?"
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
                if self.save_doc(ctx, index) {
                    self.resolve_pending(ctx, action);
                }
            }
            Some(1) => {
                self.docs[index].discard_changes();
                self.resolve_pending(ctx, action);
            }
            Some(2) => {
                self.pending = None;
                self.confirming = None;
            }
            _ => {}
        }
    }

    fn binary_prompt_window(&mut self, ctx: &egui::Context) {
        let Some(path) = self.binary_prompt.clone() else {
            return;
        };
        let mut open_anyway = false;
        let mut cancel = false;
        egui::Window::new("Binary file")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(format!(
                    "\"{}\" looks like a binary file, not text.",
                    path.display()
                ));
                ui.label("Opening it may show garbage characters.");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Open anyway").clicked() {
                        open_anyway = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });
        if open_anyway {
            self.binary_prompt = None;
            match std::fs::read(&path) {
                Ok(bytes) => self.load_document(ctx, path, bytes),
                Err(err) => self.set_status(ctx, format!("Open failed: {err}")),
            }
        } else if cancel {
            self.binary_prompt = None;
        }
    }

    fn goto_window(&mut self, ctx: &egui::Context) {
        if !self.goto_open {
            return;
        }
        let mut go = false;
        let mut close = false;
        egui::Window::new("Go to line")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                let input = ui.add(
                    egui::TextEdit::singleline(&mut self.goto_input)
                        .hint_text("line number")
                        .desired_width(120.0)
                        .id_salt("goto-input"),
                );
                if self.goto_focus {
                    input.request_focus();
                    self.goto_focus = false;
                }
                let enter = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("Go").clicked() || enter {
                    go = true;
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    close = true;
                }
            });
        if go {
            if let Ok(line) = self.goto_input.trim().parse::<usize>() {
                let pos = document::line_start_index(&self.docs[self.active].text, line);
                self.pending_selection = Some((pos, pos));
                self.editor_focus = true;
            }
            close = true;
        }
        if close {
            self.goto_open = false;
            self.goto_input.clear();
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
        let doc = &self.docs[self.active];
        let title = format!(
            "{}{} - {}",
            if doc.is_modified() { "*" } else { "" },
            doc.file_name(),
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
            && !self.allow_close
            && self.pending.is_none()
            && self.docs.iter().any(|doc| doc.is_modified())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.request_action(ctx, PendingAction::Quit);
        }

        if let Some(rect) = ctx.input(|i| i.viewport().inner_rect) {
            self.settings.window_size = Some([rect.width(), rect.height()]);
        }

        let now = ctx.input(|i| i.time);
        if let Some((_, deadline)) = &self.status {
            if now > *deadline {
                self.status = None;
            }
        }
        if now - self.last_disk_check > 1.0 {
            self.last_disk_check = now;
            for doc in &mut self.docs {
                doc.check_disk();
            }
        }
        // Keep checking for external file changes while idle.
        ctx.request_repaint_after(std::time::Duration::from_secs(1));

        ctx.set_visuals(if self.settings.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        });
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            ctx.style_mut_of(theme, |style| {
                style.text_styles.insert(
                    egui::TextStyle::Monospace,
                    egui::FontId::monospace(self.settings.font_size),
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
        self.update_find();

        egui::Panel::top("menu_bar").show(ui, |ui| {
            self.menu_bar(ctx, ui);
        });
        egui::Panel::top("tabs_bar").show(ui, |ui| {
            self.tabs_bar(ctx, ui);
        });
        if self.find.open {
            egui::Panel::top("find_bar").show(ui, |ui| {
                self.find_bar(ctx, ui);
            });
        }
        if self.docs[self.active].externally_modified {
            egui::Panel::top("disk_banner").show(ui, |ui| {
                self.file_changed_banner(ctx, ui);
            });
        }
        egui::Panel::bottom("status_bar").show(ui, |ui| {
            self.status_bar(ui);
        });
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::same(6)))
            .show(ui, |ui| {
                self.editor(ui);
            });

        self.confirm_dialog(ctx);
        self.binary_prompt_window(ctx);
        self.goto_window(ctx);
        self.update_title(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.settings.save();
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
    let settings = Settings::load();
    let size = settings.window_size.unwrap_or([1100.0, 720.0]);
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([size[0].max(480.0), size[1].max(320.0)])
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
        Box::new(move |cc| Ok(Box::new(TextEditorApp::new(cc, settings)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_buffer_expands_tabs() {
        let mut text = String::from("ab");
        {
            let mut buffer = TabBuffer {
                inner: &mut text,
                tab_width: 4,
                spaces: true,
                auto_indent: false,
            };
            let inserted = buffer.insert_text("\t", CharIndex(1));
            assert_eq!(inserted, 4);
        }
        assert_eq!(text, "a    b");
    }

    #[test]
    fn tab_buffer_keeps_indentation() {
        let mut text = String::from("    foo");
        {
            let mut buffer = TabBuffer {
                inner: &mut text,
                tab_width: 4,
                spaces: true,
                auto_indent: true,
            };
            let inserted = buffer.insert_text("\n", CharIndex(7));
            assert_eq!(inserted, 5); // newline + 4 spaces
        }
        assert_eq!(text, "    foo\n    ");
    }

    #[test]
    fn tab_buffer_without_auto_indent() {
        let mut text = String::from("  foo");
        {
            let mut buffer = TabBuffer {
                inner: &mut text,
                tab_width: 4,
                spaces: true,
                auto_indent: false,
            };
            buffer.insert_text("\n", CharIndex(5));
        }
        assert_eq!(text, "  foo\n");
    }
}
