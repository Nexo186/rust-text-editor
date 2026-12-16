//! Document state, text encodings and file handling.

use std::path::PathBuf;
use std::time::SystemTime;

/// Text encoding of the file currently open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Encoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
}

/// Result of decoding bytes into text.
pub struct Decoded {
    pub text: String,
    /// True when some bytes could not be decoded and were replaced.
    pub lossy: bool,
}

impl Encoding {
    /// Detect the encoding of a file from its BOM, or from the byte pattern for
    /// UTF-16 files without a BOM.
    pub fn detect(bytes: &[u8]) -> Self {
        if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
            Self::Utf8Bom
        } else if bytes.starts_with(&[0xFF, 0xFE]) {
            Self::Utf16Le
        } else if bytes.starts_with(&[0xFE, 0xFF]) {
            Self::Utf16Be
        } else {
            match utf16_parity(bytes) {
                Some(true) => Self::Utf16Le,
                Some(false) => Self::Utf16Be,
                None => Self::Utf8,
            }
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 BOM",
            Self::Utf16Le => "UTF-16 LE",
            Self::Utf16Be => "UTF-16 BE",
        }
    }

    pub fn decode(self, bytes: &[u8]) -> Decoded {
        match self {
            Self::Utf8 => decode_utf8(bytes),
            Self::Utf8Bom => decode_utf8(bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)),
            Self::Utf16Le => decode_utf16(utf16_body(bytes), u16::from_le_bytes),
            Self::Utf16Be => decode_utf16(utf16_body(bytes), u16::from_be_bytes),
        }
    }

    pub fn encode(self, text: &str) -> Vec<u8> {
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

fn utf16_body(bytes: &[u8]) -> &[u8] {
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        &bytes[2..]
    } else {
        bytes
    }
}

fn decode_utf8(bytes: &[u8]) -> Decoded {
    match std::str::from_utf8(bytes) {
        Ok(text) => Decoded {
            text: text.to_owned(),
            lossy: false,
        },
        Err(_) => Decoded {
            text: String::from_utf8_lossy(bytes).into_owned(),
            lossy: true,
        },
    }
}

fn decode_utf16(bytes: &[u8], to_u16: fn([u8; 2]) -> u16) -> Decoded {
    let mut lossy = bytes.len() % 2 != 0;
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|chunk| to_u16([chunk[0], chunk[1]]))
        .collect();
    let mut text = String::with_capacity(units.len());
    for decoded in char::decode_utf16(units) {
        match decoded {
            Ok(c) => text.push(c),
            Err(_) => {
                text.push(char::REPLACEMENT_CHARACTER);
                lossy = true;
            }
        }
    }
    Decoded { text, lossy }
}

fn encode_utf16(text: &str, bom: [u8; 2], to_bytes: fn(u16) -> [u8; 2]) -> Vec<u8> {
    let mut out = bom.to_vec();
    for unit in text.encode_utf16() {
        out.extend_from_slice(&to_bytes(unit));
    }
    out
}

/// Guess whether `bytes` are UTF-16 without a BOM.
///
/// Returns `Some(true)` for little-endian, `Some(false)` for big-endian and
/// `None` when the data does not look like UTF-16.
pub fn utf16_parity(bytes: &[u8]) -> Option<bool> {
    let sample = &bytes[..bytes.len().min(8192)];
    let units = sample.len() / 2;
    if units < 2 {
        return None;
    }
    let mut zero_even = 0usize;
    let mut zero_odd = 0usize;
    for chunk in sample.chunks_exact(2) {
        if chunk[0] == 0 {
            zero_even += 1;
        }
        if chunk[1] == 0 {
            zero_odd += 1;
        }
    }
    let zeros = zero_even + zero_odd;
    if zeros * 100 < units * 20 {
        return None;
    }
    if zero_odd >= 4 * (zero_even + 1) && zero_odd * 100 >= units * 30 {
        Some(true)
    } else if zero_even >= 4 * (zero_odd + 1) && zero_even * 100 >= units * 30 {
        Some(false)
    } else {
        None
    }
}

/// Heuristic: does this look like a binary file rather than text?
pub fn looks_binary(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return false;
    }
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF])
        || bytes.starts_with(&[0xFF, 0xFE])
        || bytes.starts_with(&[0xFE, 0xFF])
    {
        return false;
    }
    if utf16_parity(bytes).is_some() {
        return false;
    }
    let sample = &bytes[..bytes.len().min(8192)];
    if sample.contains(&0) {
        return true;
    }
    let control = sample
        .iter()
        .filter(|&&b| b < 0x09 || (0x0E..0x20).contains(&b))
        .count();
    control * 100 > sample.len() * 10
}

// ---------------------------------------------------------------------------
// Text helpers

pub fn char_to_byte(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map(|(byte, _)| byte)
        .unwrap_or(text.len())
}

/// Character index of the start of the line containing `char_index`.
pub fn line_start(text: &str, char_index: usize) -> usize {
    let mut start = 0;
    for (i, c) in text.chars().enumerate().take(char_index) {
        if c == '\n' {
            start = i + 1;
        }
    }
    start
}

/// 1-based line and column of a character index.
pub fn line_col(text: &str, char_index: usize) -> (usize, usize) {
    let start = line_start(text, char_index);
    let line = text.chars().take(start).filter(|c| *c == '\n').count() + 1;
    (line, char_index.saturating_sub(start) + 1)
}

pub fn line_count(text: &str) -> usize {
    text.split('\n').count()
}

/// Leading whitespace of the line containing `char_index`.
pub fn line_indent_at(text: &str, char_index: usize) -> String {
    let start = line_start(text, char_index);
    text.chars()
        .skip(start)
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect()
}

/// Character index of the start of 1-based `line` (clamped to the text length).
pub fn line_start_index(text: &str, line: usize) -> usize {
    if line <= 1 {
        return 0;
    }
    let mut current = 1;
    for (i, c) in text.chars().enumerate() {
        if c == '\n' {
            current += 1;
            if current == line {
                return i + 1;
            }
        }
    }
    text.chars().count()
}

// ---------------------------------------------------------------------------
// Document

pub struct Document {
    /// Stable id, used to keep per-tab widget state.
    pub id: u64,
    pub text: String,
    pub saved_text: String,
    pub path: Option<PathBuf>,
    pub encoding: Encoding,
    /// Last known modification time of the file on disk.
    pub disk_modified: Option<SystemTime>,
    pub externally_modified: bool,
    /// True when the file could not be fully decoded.
    pub lossy: bool,
    pub line: usize,
    pub column: usize,
}

impl Document {
    pub fn untitled(id: u64) -> Self {
        Self {
            id,
            text: String::new(),
            saved_text: String::new(),
            path: None,
            encoding: Encoding::Utf8,
            disk_modified: None,
            externally_modified: false,
            lossy: false,
            line: 1,
            column: 1,
        }
    }

    pub fn from_bytes(id: u64, path: PathBuf, bytes: &[u8]) -> Self {
        let encoding = Encoding::detect(bytes);
        let decoded = encoding.decode(bytes);
        let mut doc = Self {
            id,
            text: decoded.text.clone(),
            saved_text: decoded.text,
            path: Some(path),
            encoding,
            disk_modified: None,
            externally_modified: false,
            lossy: decoded.lossy,
            line: 1,
            column: 1,
        };
        doc.sync_disk_meta();
        doc
    }

    pub fn is_modified(&self) -> bool {
        self.text != self.saved_text
    }

    /// Treat the current text as saved (used when discarding changes).
    pub fn discard_changes(&mut self) {
        self.saved_text = self.text.clone();
    }

    pub fn file_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".to_owned())
    }

    fn sync_disk_meta(&mut self) {
        self.disk_modified = self
            .path
            .as_ref()
            .and_then(|path| std::fs::metadata(path).ok())
            .and_then(|meta| meta.modified().ok());
    }

    /// Flag the document when the file on disk changed since we last read/wrote it.
    pub fn check_disk(&mut self) {
        let Some(path) = &self.path else {
            return;
        };
        let Ok(modified) = std::fs::metadata(path).and_then(|meta| meta.modified()) else {
            return;
        };
        match self.disk_modified {
            Some(known) if modified != known => self.externally_modified = true,
            None => self.disk_modified = Some(modified),
            _ => {}
        }
    }

    /// Keep the current text and stop warning about external changes.
    pub fn accept_disk_changes(&mut self) {
        self.externally_modified = false;
        self.sync_disk_meta();
    }

    /// Re-read the file from disk, discarding the in-memory text.
    pub fn reload(&mut self) -> Result<(), String> {
        let Some(path) = self.path.clone() else {
            return Ok(());
        };
        let bytes = std::fs::read(&path).map_err(|err| format!("Reload failed: {err}"))?;
        let encoding = Encoding::detect(&bytes);
        let decoded = encoding.decode(&bytes);
        self.text = decoded.text.clone();
        self.saved_text = decoded.text;
        self.encoding = encoding;
        self.lossy = decoded.lossy;
        self.externally_modified = false;
        self.sync_disk_meta();
        Ok(())
    }

    pub fn save_to(&mut self, path: PathBuf) -> Result<(), String> {
        std::fs::write(&path, self.encoding.encode(&self.text))
            .map_err(|err| format!("Save failed: {err}"))?;
        self.path = Some(path);
        self.saved_text = self.text.clone();
        self.lossy = false;
        self.externally_modified = false;
        self.sync_disk_meta();
        Ok(())
    }

    pub fn save_as(&mut self) -> Result<bool, String> {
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
            Some(path) => {
                self.save_to(path)?;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    pub fn save(&mut self) -> Result<bool, String> {
        match self.path.clone() {
            Some(path) => {
                self.save_to(path)?;
                Ok(true)
            }
            None => self.save_as(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "hello\r\nمرحبا שלום 你好 한국어 こんにちは 🦀";

    #[test]
    fn encoding_round_trip() {
        for encoding in [
            Encoding::Utf8,
            Encoding::Utf8Bom,
            Encoding::Utf16Le,
            Encoding::Utf16Be,
        ] {
            let bytes = encoding.encode(SAMPLE);
            assert_eq!(Encoding::detect(&bytes), encoding);
            let decoded = encoding.decode(&bytes);
            assert_eq!(decoded.text, SAMPLE);
            assert!(!decoded.lossy);
        }
    }

    #[test]
    fn invalid_utf8_is_lossy() {
        let decoded = Encoding::Utf8.decode(&[0x61, 0xFF, 0x62]);
        assert!(decoded.lossy);
        assert!(decoded.text.starts_with('a'));
        assert!(decoded.text.ends_with('b'));
    }

    #[test]
    fn bomless_utf16_is_detected() {
        let bytes: Vec<u8> = "hello world"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(Encoding::detect(&bytes), Encoding::Utf16Le);
        assert_eq!(Encoding::Utf16Le.decode(&bytes).text, "hello world");

        let bytes: Vec<u8> = "hello world"
            .encode_utf16()
            .flat_map(u16::to_be_bytes)
            .collect();
        assert_eq!(Encoding::detect(&bytes), Encoding::Utf16Be);
        assert_eq!(Encoding::Utf16Be.decode(&bytes).text, "hello world");
    }

    #[test]
    fn binary_detection() {
        assert!(!looks_binary(b"plain text"));
        assert!(!looks_binary(SAMPLE.as_bytes()));
        assert!(looks_binary(&[0x7F, b'E', b'L', b'F', 0, 0, 0, 1]));
        assert!(!looks_binary(&[0xFF, 0xFE, b'h', 0, b'i', 0]));
    }

    #[test]
    fn line_helpers() {
        let text = "one\ntwo\nthree";
        assert_eq!(line_count(text), 3);
        assert_eq!(line_col(text, 0), (1, 1));
        assert_eq!(line_col(text, 4), (2, 1));
        assert_eq!(line_col(text, 5), (2, 2));
        assert_eq!(line_start(text, 6), 4);
        assert_eq!(line_start_index(text, 2), 4);
        assert_eq!(line_start_index(text, 3), 8);
        assert_eq!(line_start_index(text, 99), text.chars().count());
        assert_eq!(char_to_byte("héllo", 2), 3);
        assert_eq!(char_to_byte("héllo", 99), 6);
    }

    #[test]
    fn indentation_is_kept() {
        assert_eq!(line_indent_at("    code\nx", 7), "    ");
        assert_eq!(line_indent_at("\tif x {", 3), "\t");
        assert_eq!(line_indent_at("no indent", 4), "");
    }

    #[test]
    fn document_file_round_trip() {
        let path = std::env::temp_dir().join(format!(
            "rust-text-editor-test-{}-{}.txt",
            std::process::id(),
            "roundtrip"
        ));
        std::fs::write(&path, "héllo\nworld").unwrap();
        let bytes = std::fs::read(&path).unwrap();

        let mut doc = Document::from_bytes(0, path.clone(), &bytes);
        assert_eq!(doc.text, "héllo\nworld");
        assert!(!doc.is_modified());

        doc.text.push('!');
        assert!(doc.is_modified());
        doc.save_to(path.clone()).unwrap();
        assert!(!doc.is_modified());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "héllo\nworld!");

        doc.text = "changed on disk".to_owned();
        doc.saved_text = doc.text.clone();
        std::fs::write(&path, "external").unwrap();
        doc.check_disk();
        assert!(doc.externally_modified);
        doc.reload().unwrap();
        assert_eq!(doc.text, "external");
        assert!(!doc.externally_modified);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn open_error_is_reported() {
        let mut doc = Document::untitled(0);
        doc.path = Some(PathBuf::from("Z:\\does\\not\\exist.txt"));
        assert!(doc.reload().is_err());
    }
}
