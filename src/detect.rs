use std::io::{Cursor, Read, Seek};
use std::path::Path;

const MAX_CONTENT_TYPES_BYTES: u64 = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFormat {
    PlainText,
    Html,
    Docx,
    Xlsx,
    Pptx,
    Binary,
}

impl FileFormat {
    pub fn matches_type(&self, ty: &str) -> bool {
        match self {
            FileFormat::PlainText => matches!(ty, "txt" | "text"),
            FileFormat::Html => matches!(ty, "html" | "htm" | "xhtml"),
            FileFormat::Docx => matches!(ty, "docx" | "office" | "ooxml"),
            FileFormat::Xlsx => matches!(ty, "xlsx" | "office" | "ooxml"),
            FileFormat::Pptx => matches!(ty, "pptx" | "office" | "ooxml"),
            FileFormat::Binary => false,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            FileFormat::PlainText => "txt",
            FileFormat::Html => "html",
            FileFormat::Docx => "docx",
            FileFormat::Xlsx => "xlsx",
            FileFormat::Pptx => "pptx",
            FileFormat::Binary => "binary",
        }
    }
}

pub fn is_known_type(ty: &str) -> bool {
    matches!(
        ty,
        "txt" | "text" | "html" | "htm" | "xhtml" | "docx" | "xlsx" | "pptx" | "office" | "ooxml"
    )
}

/// Returns true if `bytes` begins with a ZIP local file header, EOCD, or data descriptor signature.
pub fn is_zip_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04")
        || bytes.starts_with(b"PK\x05\x06")
        || bytes.starts_with(b"PK\x07\x08")
}

/// Inspect a ZIP container's entries (and `[Content_Types].xml` if needed) to identify OOXML formats.
/// Returns `None` for generic ZIP archives lacking `[Content_Types].xml` or OOXML markers.
pub fn detect_ooxml_from_reader<R: Read + Seek>(reader: R) -> Option<FileFormat> {
    let mut archive = zip::ZipArchive::new(reader).ok()?;
    let mut has_content_types = false;
    let mut content_types_index: Option<usize> = None;
    let mut has_word = false;
    let mut has_xl = false;
    let mut has_ppt = false;

    for i in 0..archive.len() {
        let name = match archive.name_for_index(i) {
            Some(Ok(n)) => n,
            _ => continue,
        };
        let normalized = name.replace('\\', "/");
        let trimmed = normalized.trim_start_matches('/');
        let lower = trimmed.to_ascii_lowercase();

        if lower == "[content_types].xml" {
            has_content_types = true;
            content_types_index = Some(i);
        } else if lower.starts_with("word/") {
            has_word = true;
        } else if lower.starts_with("xl/") {
            has_xl = true;
        } else if lower.starts_with("ppt/") {
            has_ppt = true;
        }
    }

    if !has_content_types {
        return None;
    }

    if has_word {
        return Some(FileFormat::Docx);
    }
    if has_xl {
        return Some(FileFormat::Xlsx);
    }
    if has_ppt {
        return Some(FileFormat::Pptx);
    }

    let idx = content_types_index?;
    let entry = archive.by_index(idx).ok()?;
    let mut buf = Vec::new();
    entry
        .take(MAX_CONTENT_TYPES_BYTES)
        .read_to_end(&mut buf)
        .ok()?;
    let xml_lower = buf.to_ascii_lowercase();

    if contains_subslice(&xml_lower, b"wordprocessingml") || contains_subslice(&xml_lower, b"ms-word")
    {
        Some(FileFormat::Docx)
    } else if contains_subslice(&xml_lower, b"spreadsheetml")
        || contains_subslice(&xml_lower, b"ms-excel")
    {
        Some(FileFormat::Xlsx)
    } else if contains_subslice(&xml_lower, b"presentationml")
        || contains_subslice(&xml_lower, b"ms-powerpoint")
    {
        Some(FileFormat::Pptx)
    } else {
        None
    }
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// Detect file format using extension and header magic/heuristic bytes.
pub fn detect_format(path: Option<&Path>, header: &[u8]) -> FileFormat {
    let ext = path
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());

    if let Some(ref ext) = ext {
        match ext.as_str() {
            "docx" | "docm" | "dotx" | "dotm" => return FileFormat::Docx,
            "xlsx" | "xlsm" | "xltx" | "xltm" | "xlam" | "xlsb" => return FileFormat::Xlsx,
            "pptx" | "pptm" | "potx" | "potm" | "ppsx" | "ppsm" => return FileFormat::Pptx,
            "html" | "htm" | "xhtml" => return FileFormat::Html,
            _ => {}
        }
    }

    // Disambiguate ZIP-based containers (extensionless or renamed OOXML vs generic ZIP).
    if is_zip_magic(header) {
        if let Some(ooxml_fmt) = detect_ooxml_from_reader(Cursor::new(header)) {
            return ooxml_fmt;
        }
        return FileFormat::Binary;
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
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn build_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            for (name, content) in entries {
                writer.start_file(*name, opts).unwrap();
                writer.write_all(content).unwrap();
            }
            writer.finish().unwrap();
        }
        cursor.into_inner()
    }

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
    fn detects_ooxml_by_extension_even_when_corrupt_or_encrypted() {
        assert_eq!(
            detect_format(Some(Path::new("report.docx")), b"not a zip"),
            FileFormat::Docx
        );
        assert_eq!(
            detect_format(Some(Path::new("secret.DOCX")), b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1"),
            FileFormat::Docx
        );
        assert_eq!(
            detect_format(Some(Path::new("model.xlsx")), b"garbage"),
            FileFormat::Xlsx
        );
        assert_eq!(
            detect_format(Some(Path::new("book.xlsm")), b"garbage"),
            FileFormat::Xlsx
        );
        assert_eq!(
            detect_format(Some(Path::new("deck.pptx")), b"garbage"),
            FileFormat::Pptx
        );
        assert_eq!(
            detect_format(Some(Path::new("show.ppsx")), b"garbage"),
            FileFormat::Pptx
        );
    }

    #[test]
    fn detects_extensionless_and_renamed_ooxml_and_skips_generic_zip() {
        let docx_bytes = build_zip(&[
            ("[Content_Types].xml", b"<Types/>"),
            ("word/document.xml", b"<w:document/>"),
        ]);
        assert_eq!(detect_format(None, &docx_bytes), FileFormat::Docx);
        assert_eq!(
            detect_format(Some(Path::new("renamed.zip")), &docx_bytes),
            FileFormat::Docx
        );

        let xlsx_bytes = build_zip(&[
            ("[Content_Types].xml", b"<Types/>"),
            ("xl/workbook.xml", b"<workbook/>"),
        ]);
        assert_eq!(detect_format(None, &xlsx_bytes), FileFormat::Xlsx);

        let pptx_bytes = build_zip(&[
            ("[Content_Types].xml", b"<Types/>"),
            ("ppt/presentation.xml", b"<p:presentation/>"),
        ]);
        assert_eq!(detect_format(None, &pptx_bytes), FileFormat::Pptx);

        // Fallback to MIME type inside [Content_Types].xml without conventional folder prefix.
        let mime_only = build_zip(&[(
            "[Content_Types].xml",
            b"<Types><Override ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/></Types>",
        )]);
        assert_eq!(detect_format(None, &mime_only), FileFormat::Xlsx);

        // Generic ZIP without [Content_Types].xml — even with a `word/` folder — must be Binary.
        let generic_zip = build_zip(&[("word/readme.txt", b"not a docx")]);
        assert_eq!(
            detect_format(Some(Path::new("archive.zip")), &generic_zip),
            FileFormat::Binary
        );
        assert_eq!(detect_format(None, &generic_zip), FileFormat::Binary);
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
