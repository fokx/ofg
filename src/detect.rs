use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFormat {
    PlainText,
    Html,
    Binary,
}

impl FileFormat {
    pub fn matches_type(&self, ty: &str) -> bool {
        match self {
            FileFormat::PlainText => matches!(ty, "txt" | "text"),
            FileFormat::Html => matches!(ty, "html" | "htm" | "xhtml"),
            FileFormat::Binary => false,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            FileFormat::PlainText => "txt",
            FileFormat::Html => "html",
            FileFormat::Binary => "binary",
        }
    }
}

pub fn is_known_type(ty: &str) -> bool {
    matches!(ty, "txt" | "text" | "html" | "htm" | "xhtml")
}

/// Detect file format using extension and header magic/heuristic bytes.
pub fn detect_format(path: Option<&Path>, header: &[u8]) -> FileFormat {
    let ext = path
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());

    if let Some(ref ext) = ext {
        if matches!(ext.as_str(), "html" | "htm" | "xhtml") {
            return FileFormat::Html;
        }
    }

    // Check UTF-16 BOM before the NUL-byte heuristic, since UTF-16 ASCII text contains NUL bytes.
    if header.starts_with(&[0xFF, 0xFE]) || header.starts_with(&[0xFE, 0xFF]) {
        return FileFormat::PlainText;
    }

    // UTF-8 BOM: sniff HTML only when extension is absent.
    if let Some(rest) = header.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        if ext.is_none() && looks_like_html(rest) {
            return FileFormat::Html;
        }
        return FileFormat::PlainText;
    }

    // Binary heuristic: skip files containing NUL bytes.
    if header.contains(&0) {
        return FileFormat::Binary;
    }

    if ext.is_none() && looks_like_html(header) {
        return FileFormat::Html;
    }

    FileFormat::PlainText
}

fn looks_like_html(bytes: &[u8]) -> bool {
    let trimmed = trim_ascii_start(bytes);
    let prefix_len = trimmed.len().min(32);
    let prefix = trimmed[..prefix_len].to_ascii_lowercase();
    prefix.starts_with(b"<!doctype html") || prefix.starts_with(b"<html")
}

fn trim_ascii_start(mut bytes: &[u8]) -> &[u8] {
    while let Some((b, rest)) = bytes.split_first() {
        if b.is_ascii_whitespace() {
            bytes = rest;
        } else {
            break;
        }
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_html_by_extension() {
        assert_eq!(
            detect_format(Some(Path::new("index.html")), b"hello"),
            FileFormat::Html
        );
        assert_eq!(
            detect_format(Some(Path::new("page.HTM")), b"hello"),
            FileFormat::Html
        );
        assert_eq!(
            detect_format(Some(Path::new("doc.xhtml")), b"hello"),
            FileFormat::Html
        );
    }

    #[test]
    fn detects_plain_text_and_utf16_bom() {
        assert_eq!(
            detect_format(Some(Path::new("notes.txt")), b"plain text"),
            FileFormat::PlainText
        );
        assert_eq!(
            detect_format(Some(Path::new("u16le.txt")), b"\xFF\xFEh\x00i\x00"),
            FileFormat::PlainText
        );
        assert_eq!(
            detect_format(Some(Path::new("u16be.txt")), b"\xFE\xFF\x00h\x00i"),
            FileFormat::PlainText
        );
    }

    #[test]
    fn detects_binary_via_nul_byte() {
        assert_eq!(
            detect_format(Some(Path::new("blob.bin")), b"abc\x00def"),
            FileFormat::Binary
        );
        assert_eq!(detect_format(None, b"\x89PNG\r\n\x1a\n\x00"), FileFormat::Binary);
    }

    #[test]
    fn detects_extensionless_html() {
        assert_eq!(
            detect_format(None, b"  <!DOCTYPE html><html><body>hi</body></html>"),
            FileFormat::Html
        );
        assert_eq!(
            detect_format(None, b"\xEF\xBB\xBF<html><body>hi</body></html>"),
            FileFormat::Html
        );
    }
}
