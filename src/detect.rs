use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;

const MAX_CONTENT_TYPES_BYTES: u64 = 512 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFormat {
    PlainText,
    Html,
    Docx,
    Xlsx,
    Pptx,
    Doc,
    Xls,
    Ppt,
    Pdf,
    Zip,
    SevenZ,
    Rar,
    Binary,
}

impl FileFormat {
    pub fn is_archive(&self) -> bool {
        matches!(self, FileFormat::Zip | FileFormat::SevenZ | FileFormat::Rar)
    }

    pub fn matches_type(&self, ty: &str) -> bool {
        match self {
            FileFormat::PlainText => matches!(ty, "txt" | "text"),
            FileFormat::Html => matches!(ty, "html" | "htm" | "xhtml"),
            FileFormat::Docx => matches!(ty, "docx" | "office" | "ooxml"),
            FileFormat::Xlsx => matches!(ty, "xlsx" | "office" | "ooxml"),
            FileFormat::Pptx => matches!(ty, "pptx" | "office" | "ooxml"),
            FileFormat::Doc => matches!(ty, "doc" | "office" | "ole2"),
            FileFormat::Xls => matches!(ty, "xls" | "office" | "ole2"),
            FileFormat::Ppt => matches!(ty, "ppt" | "office" | "ole2"),
            FileFormat::Pdf => matches!(ty, "pdf"),
            FileFormat::Zip => matches!(ty, "zip" | "archive"),
            FileFormat::SevenZ => matches!(ty, "7z" | "sevenz" | "archive"),
            FileFormat::Rar => matches!(ty, "rar" | "archive"),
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
            FileFormat::Doc => "doc",
            FileFormat::Xls => "xls",
            FileFormat::Ppt => "ppt",
            FileFormat::Pdf => "pdf",
            FileFormat::Zip => "zip",
            FileFormat::SevenZ => "7z",
            FileFormat::Rar => "rar",
            FileFormat::Binary => "binary",
        }
    }
}

pub fn is_known_type(ty: &str) -> bool {
    matches!(
        ty,
        "txt"
            | "text"
            | "html"
            | "htm"
            | "xhtml"
            | "docx"
            | "xlsx"
            | "pptx"
            | "doc"
            | "xls"
            | "ppt"
            | "pdf"
            | "office"
            | "ooxml"
            | "ole2"
            | "zip"
            | "7z"
            | "sevenz"
            | "rar"
            | "archive"
    )
}

pub fn is_archive_type(ty: &str) -> bool {
    matches!(ty, "zip" | "7z" | "sevenz" | "rar" | "archive")
}

/// Returns true if `bytes` begins with the 7z magic signature.
pub fn is_7z_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C])
}

/// Returns true if `bytes` begins with a RAR4 or RAR5 magic signature.
pub fn is_rar_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(b"Rar!\x1A\x07\x00") || bytes.starts_with(b"Rar!\x1A\x07\x01\x00")
}

/// Returns true if `bytes` begins with the OLE2/CFBF magic signature.
pub fn is_ole2_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(&office_oxide::cfb::CFB_SIGNATURE)
}

/// Returns true if `bytes` begins with a PDF magic header (`%PDF-`),
/// allowing an optional UTF-8 BOM and leading ASCII whitespace.
pub fn is_pdf_magic(bytes: &[u8]) -> bool {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    trim_ascii_start(bytes).starts_with(b"%PDF-")
}

/// Inspect an OLE2/CFBF container's root streams/storages to identify legacy Office formats.
/// Returns `None` for encrypted OOXML containers or non-Office CFB files.
pub fn detect_ole2_from_reader<R: Read + Seek>(mut reader: R) -> Option<FileFormat> {
    reader.seek(SeekFrom::Start(0)).ok()?;
    let cfb = office_oxide::cfb::CfbReader::new(reader).ok()?;
    if cfb.has_stream("WordDocument") {
        Some(FileFormat::Doc)
    } else if cfb.has_stream("Workbook") || cfb.has_stream("Book") {
        Some(FileFormat::Xls)
    } else if cfb.has_stream("PowerPoint Document")
        || cfb.has_root_entry("PP97_DUALSTORAGE")
        || cfb
            .find_entry_by_path("PP97_DUALSTORAGE/PowerPoint Document")
            .is_some()
    {
        Some(FileFormat::Ppt)
    } else {
        None
    }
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
            "doc" | "dot" => return FileFormat::Doc,
            "xls" | "xlt" | "xla" => return FileFormat::Xls,
            "ppt" | "pot" | "pps" => return FileFormat::Ppt,
            "pdf" => return FileFormat::Pdf,
            "html" | "htm" | "xhtml" => return FileFormat::Html,
            _ => {}
        }
    }

    // Disambiguate ZIP-based containers (extensionless or renamed OOXML vs generic ZIP).
    if is_zip_magic(header) {
        if let Some(ooxml_fmt) = detect_ooxml_from_reader(Cursor::new(header)) {
            return ooxml_fmt;
        }
        return FileFormat::Zip;
    }

    // Detect 7z and RAR archives by magic header.
    if is_7z_magic(header) {
        return FileFormat::SevenZ;
    }
    if is_rar_magic(header) {
        return FileFormat::Rar;
    }

    // Archive extension fallback (so corrupt/truncated archives emit warnings rather than being skipped).
    if let Some(ref ext) = ext {
        match ext.as_str() {
            "zip" => return FileFormat::Zip,
            "7z" => return FileFormat::SevenZ,
            "rar" => return FileFormat::Rar,
            _ => {}
        }
    }

    // Disambiguate OLE2/CFBF containers (extensionless or renamed legacy Office vs other CFB).
    if is_ole2_magic(header) {
        if let Some(ole2_fmt) = detect_ole2_from_reader(Cursor::new(header)) {
            return ole2_fmt;
        }
        return FileFormat::Binary;
    }

    // Detect PDF by magic header (`%PDF-`) before the NUL-byte binary heuristic.
    if is_pdf_magic(header) {
        return FileFormat::Pdf;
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

        // Generic ZIP without [Content_Types].xml — even with a `word/` folder — must be Zip (not OOXML).
        let generic_zip = build_zip(&[("word/readme.txt", b"not a docx")]);
        assert_eq!(
            detect_format(Some(Path::new("archive.zip")), &generic_zip),
            FileFormat::Zip
        );
        assert_eq!(detect_format(None, &generic_zip), FileFormat::Zip);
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

    fn build_test_cfb(entries: &[(&str, u8, &[u8])]) -> Vec<u8> {
        const NO_ENTRY: u32 = 0xFFFF_FFFF;
        const END_OF_CHAIN: u32 = 0xFFFF_FFFE;
        const FAT_SECT: u32 = 0xFFFF_FFFD;
        const FREE_SECT: u32 = 0xFFFF_FFFF;
        let sector_size = 512usize;

        let mut stream_sectors: Vec<Option<(u32, u32)>> = Vec::new();
        let mut next_sector: u32 = 2; // 0 = dir, 1 = FAT
        let mut fat_entries: Vec<u32> = vec![END_OF_CHAIN, FAT_SECT];
        let mut data_buf: Vec<u8> = Vec::new();

        for &(_, kind, data) in entries {
            if kind == 2 {
                let start = next_sector;
                let sectors = data.len().div_ceil(sector_size).max(1);
                for s in 0..sectors {
                    fat_entries.push(if s + 1 == sectors {
                        END_OF_CHAIN
                    } else {
                        start + (s as u32) + 1
                    });
                }
                let start_off = data_buf.len();
                data_buf.resize(start_off + sectors * sector_size, 0);
                data_buf[start_off..start_off + data.len()].copy_from_slice(data);
                next_sector += sectors as u32;
                stream_sectors.push(Some((start, data.len() as u32)));
            } else {
                stream_sectors.push(None);
            }
        }

        let mut file = vec![0u8; (1 + 2) * sector_size + data_buf.len()];
        file[0..8].copy_from_slice(&office_oxide::cfb::CFB_SIGNATURE);
        file[0x18..0x1A].copy_from_slice(&0x003Eu16.to_le_bytes());
        file[0x1A..0x1C].copy_from_slice(&3u16.to_le_bytes());
        file[0x1C..0x1E].copy_from_slice(&0xFFFEu16.to_le_bytes());
        file[0x1E..0x20].copy_from_slice(&9u16.to_le_bytes());
        file[0x20..0x22].copy_from_slice(&6u16.to_le_bytes());
        file[0x2C..0x30].copy_from_slice(&1u32.to_le_bytes());
        file[0x30..0x34].copy_from_slice(&0u32.to_le_bytes());
        file[0x38..0x3C].copy_from_slice(&0u32.to_le_bytes());
        file[0x3C..0x40].copy_from_slice(&END_OF_CHAIN.to_le_bytes());
        file[0x40..0x44].copy_from_slice(&0u32.to_le_bytes());
        file[0x44..0x48].copy_from_slice(&END_OF_CHAIN.to_le_bytes());
        file[0x48..0x4C].copy_from_slice(&0u32.to_le_bytes());
        file[0x4C..0x50].copy_from_slice(&1u32.to_le_bytes());
        for i in 1..109 {
            let off = 0x4C + i * 4;
            file[off..off + 4].copy_from_slice(&FREE_SECT.to_le_bytes());
        }

        // Write directory entries as a linear right-sibling chain under Root Entry.
        let dir_off = sector_size;
        for (i, &(name, kind, _)) in entries.iter().enumerate() {
            let buf = &mut file[dir_off + i * 128..dir_off + (i + 1) * 128];
            let utf16: Vec<u16> = name.encode_utf16().collect();
            for (j, &ch) in utf16.iter().enumerate() {
                buf[j * 2..j * 2 + 2].copy_from_slice(&ch.to_le_bytes());
            }
            let name_size = ((utf16.len() + 1) * 2) as u16;
            buf[0x40..0x42].copy_from_slice(&name_size.to_le_bytes());
            buf[0x42] = kind;
            buf[0x43] = 1;
            buf[0x44..0x48].copy_from_slice(&NO_ENTRY.to_le_bytes());
            let right = if i > 0 && i + 1 < entries.len() {
                (i + 1) as u32
            } else {
                NO_ENTRY
            };
            let child = if i == 0 && entries.len() > 1 {
                1u32
            } else {
                NO_ENTRY
            };
            buf[0x48..0x4C].copy_from_slice(&right.to_le_bytes());
            buf[0x4C..0x50].copy_from_slice(&child.to_le_bytes());
            let (start, size) = stream_sectors[i].unwrap_or((END_OF_CHAIN, 0));
            buf[0x74..0x78].copy_from_slice(&start.to_le_bytes());
            buf[0x78..0x7C].copy_from_slice(&size.to_le_bytes());
        }

        let fat_off = 2 * sector_size;
        for i in 0..128 {
            let v = fat_entries.get(i).copied().unwrap_or(FREE_SECT);
            file[fat_off + i * 4..fat_off + i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        file[3 * sector_size..].copy_from_slice(&data_buf);
        file
    }

    #[test]
    fn detects_ole2_by_extension_even_when_corrupt() {
        assert_eq!(
            detect_format(Some(Path::new("memo.doc")), b"garbage"),
            FileFormat::Doc
        );
        assert_eq!(
            detect_format(Some(Path::new("template.DOT")), b"garbage"),
            FileFormat::Doc
        );
        assert_eq!(
            detect_format(Some(Path::new("ledger.xls")), b"garbage"),
            FileFormat::Xls
        );
        assert_eq!(
            detect_format(Some(Path::new("sheet.xlt")), b"garbage"),
            FileFormat::Xls
        );
        assert_eq!(
            detect_format(Some(Path::new("deck.ppt")), b"garbage"),
            FileFormat::Ppt
        );
        assert_eq!(
            detect_format(Some(Path::new("show.pps")), b"garbage"),
            FileFormat::Ppt
        );
    }

    #[test]
    fn detects_extensionless_ole2_by_streams_and_skips_unknown_cfb() {
        let doc_cfb = build_test_cfb(&[("Root Entry", 5, &[]), ("WordDocument", 2, b"data")]);
        assert_eq!(detect_format(None, &doc_cfb), FileFormat::Doc);

        let xls_cfb = build_test_cfb(&[("Root Entry", 5, &[]), ("Workbook", 2, b"data")]);
        assert_eq!(detect_format(None, &xls_cfb), FileFormat::Xls);

        let book_cfb = build_test_cfb(&[("Root Entry", 5, &[]), ("Book", 2, b"data")]);
        assert_eq!(detect_format(None, &book_cfb), FileFormat::Xls);

        let ppt_cfb =
            build_test_cfb(&[("Root Entry", 5, &[]), ("PowerPoint Document", 2, b"data")]);
        assert_eq!(detect_format(None, &ppt_cfb), FileFormat::Ppt);

        let dual_ppt_cfb =
            build_test_cfb(&[("Root Entry", 5, &[]), ("PP97_DUALSTORAGE", 1, &[])]);
        assert_eq!(detect_format(None, &dual_ppt_cfb), FileFormat::Ppt);

        // Encrypted OOXML or unknown CFB without an extension must be Binary.
        let unknown_cfb = build_test_cfb(&[
            ("Root Entry", 5, &[]),
            ("EncryptionInfo", 2, b"data"),
            ("EncryptedPackage", 2, b"data"),
        ]);
        assert_eq!(detect_format(None, &unknown_cfb), FileFormat::Binary);
    }

    #[test]
    fn detects_pdf_by_extension_and_magic_without_false_positives() {
        assert_eq!(
            detect_format(Some(Path::new("report.pdf")), b"garbage"),
            FileFormat::Pdf
        );
        assert_eq!(
            detect_format(Some(Path::new("REPORT.PDF")), b"garbage"),
            FileFormat::Pdf
        );
        assert_eq!(
            detect_format(None, b"%PDF-1.4\n1 0 obj\n<<>>\nendobj\n"),
            FileFormat::Pdf
        );
        assert_eq!(
            detect_format(None, b"  \x00not a pdf"),
            FileFormat::Binary
        );
        assert_eq!(
            detect_format(None, b"\xEF\xBB\xBF  %PDF-1.7\n"),
            FileFormat::Pdf
        );
        // Plain text mentioning `%PDF-` later in the body must stay PlainText.
        assert_eq!(
            detect_format(
                Some(Path::new("notes.txt")),
                b"PDF files start with %PDF- magic bytes."
            ),
            FileFormat::PlainText
        );
        assert_eq!(
            detect_format(None, b"See the header %PDF-1.4 in the spec."),
            FileFormat::PlainText
        );
    }

    #[test]
    fn detects_archive_formats_by_magic_and_extension() {
        assert_eq!(
            detect_format(None, &[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C, 0x00, 0x04]),
            FileFormat::SevenZ
        );
        assert_eq!(
            detect_format(None, b"Rar!\x1A\x07\x00\x01"),
            FileFormat::Rar
        );
        assert_eq!(
            detect_format(None, b"Rar!\x1A\x07\x01\x00\x02"),
            FileFormat::Rar
        );
        assert_eq!(
            detect_format(Some(Path::new("broken.zip")), b"not a zip"),
            FileFormat::Zip
        );
        assert_eq!(
            detect_format(Some(Path::new("broken.7z")), b"not a 7z"),
            FileFormat::SevenZ
        );
        assert_eq!(
            detect_format(Some(Path::new("broken.rar")), b"not a rar"),
            FileFormat::Rar
        );
        assert!(FileFormat::Zip.is_archive());
        assert!(FileFormat::SevenZ.is_archive());
        assert!(FileFormat::Rar.is_archive());
        assert!(!FileFormat::Docx.is_archive());
        assert!(FileFormat::Zip.matches_type("archive"));
        assert!(FileFormat::SevenZ.matches_type("7z"));
        assert!(FileFormat::SevenZ.matches_type("sevenz"));
        assert!(FileFormat::Rar.matches_type("rar"));
    }
}
