use std::fs;
use std::io::{Cursor, Write};
use std::process::{Command, Output};

use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn ofg() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ofg"))
}

fn run_ofg(args: &[&str], dir: &TempDir) -> Output {
    ofg()
        .args(args)
        .current_dir(dir.path())
        .output()
        .expect("failed to execute ofg")
}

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

fn build_sample_docx(extra_padding: bool) -> Vec<u8> {
    let content_types = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/>
</Types>"#;

    let root_rels = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

    let doc_rels = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>
</Relationships>"#;

    let header_xml = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:p><w:r><w:t>Confidential Header Banner</w:t></w:r></w:p>
</w:hdr>"#;

    let document_xml = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"
            xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <w:body>
    <w:p><w:r><w:t>Executive Summary</w:t></w:r></w:p>
    <w:p/>
    <w:p><w:r><w:t>The total budget forecast for FY26 is $1.2M.</w:t></w:r></w:p>
    <w:tbl>
      <w:tr>
        <w:tc><w:p><w:r><w:t>Department</w:t></w:r></w:p></w:tc>
        <w:tc><w:p><w:r><w:t>Engineering Allocation</w:t></w:r></w:p></w:tc>
      </w:tr>
    </w:tbl>
    <w:sectPr>
      <w:headerReference w:type="default" r:id="rId2"/>
    </w:sectPr>
  </w:body>
</w:document>"#;

    let mut entries: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", content_types.to_vec()),
        ("_rels/.rels", root_rels.to_vec()),
        ("word/_rels/document.xml.rels", doc_rels.to_vec()),
        ("word/header1.xml", header_xml.to_vec()),
        ("word/document.xml", document_xml.to_vec()),
    ];
    if extra_padding {
        // Ensure total archive size exceeds HEADER_BYTES (8192) to exercise seek/re-detect path.
        entries.push(("word/padding.bin", vec![b'P'; 12 * 1024]));
    }
    let refs: Vec<(&str, &[u8])> = entries.iter().map(|(k, v)| (*k, v.as_slice())).collect();
    build_zip(&refs)
}

fn build_sample_xlsx() -> Vec<u8> {
    let content_types = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>
  <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
  <Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
</Types>"#;

    let root_rels = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#;

    let workbook_xml = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"
          xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets>
    <sheet name="Q1" sheetId="1" r:id="rId1"/>
    <sheet name="Summary" sheetId="2" r:id="rId2"/>
  </sheets>
</workbook>"#;

    let workbook_rels = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>
</Relationships>"#;

    let shared_strings = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="3" uniqueCount="3">
  <si><t>Revenue</t></si>
  <si><t>Q1</t></si>
  <si><t>budget forecast</t></si>
</sst>"#;

    let sheet1_xml = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>
    <row r="1">
      <c r="A1" t="inlineStr"><is><t>Metric</t></is></c>
    </row>
    <row r="14">
      <c r="A14" t="s"><v>0</v></c>
      <c r="B14" t="s"><v>1</v></c>
      <c r="C14"><v>420000</v></c>
      <c r="D14" t="s"><v>2</v></c>
    </row>
  </sheetData>
</worksheet>"#;

    let sheet2_xml = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>
    <row r="3">
      <c r="A3" t="inlineStr"><is><t>Annual Total</t></is></c>
      <c r="B3" t="inlineStr"><is><t>budget forecast confirmed</t></is></c>
    </row>
  </sheetData>
</worksheet>"#;

    build_zip(&[
        ("[Content_Types].xml", content_types),
        ("_rels/.rels", root_rels),
        ("xl/workbook.xml", workbook_xml),
        ("xl/_rels/workbook.xml.rels", workbook_rels),
        ("xl/sharedStrings.xml", shared_strings),
        ("xl/worksheets/sheet1.xml", sheet1_xml),
        ("xl/worksheets/sheet2.xml", sheet2_xml),
    ])
}

fn build_sample_pptx() -> Vec<u8> {
    let content_types = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>
  <Override PartName="/ppt/slides/slide1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>
  <Override PartName="/ppt/slides/slide2.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>
  <Override PartName="/ppt/slides/slide3.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>
  <Override PartName="/ppt/notesSlides/notesSlide3.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml"/>
</Types>"#;

    let root_rels = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>
</Relationships>"#;

    let presentation_xml = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <p:sldIdLst>
    <p:sldId id="256" r:id="rId1"/>
    <p:sldId id="257" r:id="rId2"/>
    <p:sldId id="258" r:id="rId3"/>
  </p:sldIdLst>
</p:presentation>"#;

    let pres_rels = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide2.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide3.xml"/>
</Relationships>"#;

    let slide1 = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
       xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Intro Slide Title</a:t></a:r></a:p></p:txBody></p:sp>
  </p:spTree></p:cSld>
</p:sld>"#;

    let slide2 = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
       xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Agenda Overview</a:t></a:r></a:p></p:txBody></p:sp>
  </p:spTree></p:cSld>
</p:sld>"#;

    let slide3 = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
       xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp><p:txBody><a:bodyPr/><a:lstStyle/>
      <a:p><a:r><a:t>Q1 Budget Forecast Overview</a:t></a:r></a:p>
      <a:p><a:r><a:t>Supporting metrics line</a:t></a:r></a:p>
    </p:txBody></p:sp>
  </p:spTree></p:cSld>
</p:sld>"#;

    let slide3_rels = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide3.xml"/>
</Relationships>"#;

    let notes3 = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:notes xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
         xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp>
      <p:nvSpPr><p:cNvPr id="2" name="Notes Placeholder"/><p:cNvSpPr/><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr>
      <p:txBody><a:bodyPr/><a:lstStyle/>
        <a:p><a:r><a:t>Remind leadership that the budget forecast excludes capex.</a:t></a:r></a:p>
      </p:txBody>
    </p:sp>
  </p:spTree></p:cSld>
</p:notes>"#;

    build_zip(&[
        ("[Content_Types].xml", content_types),
        ("_rels/.rels", root_rels),
        ("ppt/presentation.xml", presentation_xml),
        ("ppt/_rels/presentation.xml.rels", pres_rels),
        ("ppt/slides/slide1.xml", slide1),
        ("ppt/slides/slide2.xml", slide2),
        ("ppt/slides/slide3.xml", slide3),
        ("ppt/slides/_rels/slide3.xml.rels", slide3_rels),
        ("ppt/notesSlides/notesSlide3.xml", notes3),
    ])
}

/// Minimal CFB container carrying `EncryptionInfo` and `EncryptedPackage` streams
/// to simulate a password-protected OOXML document without external fixtures.
fn build_encrypted_ooxml_cfb() -> Vec<u8> {
    const NO_ENTRY: u32 = 0xFFFF_FFFF;
    const END_OF_CHAIN: u32 = 0xFFFF_FFFE;
    const FAT_SECT: u32 = 0xFFFF_FFFD;
    const FREE_SECT: u32 = 0xFFFF_FFFF;
    let sector_size = 512usize;
    let mut file = vec![0u8; 512 + 4 * sector_size];

    file[0..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    file[0x18..0x1A].copy_from_slice(&0x003Eu16.to_le_bytes());
    file[0x1A..0x1C].copy_from_slice(&3u16.to_le_bytes());
    file[0x1C..0x1E].copy_from_slice(&0xFFFEu16.to_le_bytes());
    file[0x1E..0x20].copy_from_slice(&9u16.to_le_bytes());
    file[0x20..0x22].copy_from_slice(&6u16.to_le_bytes());
    file[0x2C..0x30].copy_from_slice(&1u32.to_le_bytes());
    file[0x30..0x34].copy_from_slice(&0u32.to_le_bytes());
    file[0x38..0x3C].copy_from_slice(&4096u32.to_le_bytes());
    file[0x3C..0x40].copy_from_slice(&END_OF_CHAIN.to_le_bytes());
    file[0x40..0x44].copy_from_slice(&0u32.to_le_bytes());
    file[0x44..0x48].copy_from_slice(&END_OF_CHAIN.to_le_bytes());
    file[0x48..0x4C].copy_from_slice(&0u32.to_le_bytes());
    file[0x4C..0x50].copy_from_slice(&1u32.to_le_bytes());
    for i in 1..109 {
        let off = 0x4C + i * 4;
        file[off..off + 4].copy_from_slice(&FREE_SECT.to_le_bytes());
    }

    fn write_dir_entry(
        buf: &mut [u8],
        name: &str,
        entry_type: u8,
        child: u32,
        start_sector: u32,
        stream_size: u32,
    ) {
        let utf16: Vec<u16> = name.encode_utf16().collect();
        for (i, &ch) in utf16.iter().enumerate() {
            let bytes = ch.to_le_bytes();
            buf[i * 2] = bytes[0];
            buf[i * 2 + 1] = bytes[1];
        }
        let name_size = ((utf16.len() + 1) * 2) as u16;
        buf[0x40..0x42].copy_from_slice(&name_size.to_le_bytes());
        buf[0x42] = entry_type;
        buf[0x43] = 1;
        buf[0x44..0x48].copy_from_slice(&NO_ENTRY.to_le_bytes());
        buf[0x48..0x4C].copy_from_slice(&NO_ENTRY.to_le_bytes());
        buf[0x4C..0x50].copy_from_slice(&child.to_le_bytes());
        buf[0x74..0x78].copy_from_slice(&start_sector.to_le_bytes());
        buf[0x78..0x7C].copy_from_slice(&stream_size.to_le_bytes());
    }

    let dir_offset = 512;
    write_dir_entry(
        &mut file[dir_offset..dir_offset + 128],
        "Root Entry",
        5,
        1,
        END_OF_CHAIN,
        0,
    );
    write_dir_entry(
        &mut file[dir_offset + 128..dir_offset + 256],
        "EncryptionInfo",
        2,
        NO_ENTRY,
        2,
        4,
    );
    write_dir_entry(
        &mut file[dir_offset + 256..dir_offset + 384],
        "EncryptedPackage",
        2,
        NO_ENTRY,
        3,
        4,
    );
    file[dir_offset + 128 + 0x48..dir_offset + 128 + 0x4C].copy_from_slice(&2u32.to_le_bytes());

    let fat_offset = 512 + sector_size;
    let write_fat = |file: &mut [u8], index: usize, value: u32| {
        let off = fat_offset + index * 4;
        file[off..off + 4].copy_from_slice(&value.to_le_bytes());
    };
    write_fat(&mut file, 0, END_OF_CHAIN);
    write_fat(&mut file, 1, FAT_SECT);
    write_fat(&mut file, 2, END_OF_CHAIN);
    write_fat(&mut file, 3, END_OF_CHAIN);
    for i in 4..128 {
        write_fat(&mut file, i, FREE_SECT);
    }

    file[512 + 2 * sector_size..512 + 2 * sector_size + 4].copy_from_slice(b"data");
    file[512 + 3 * sector_size..512 + 3 * sector_size + 4].copy_from_slice(b"data");
    file
}

#[test]
fn extracts_docx_paragraphs_tables_and_headers() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("vendor_review.docx"), build_sample_docx(false)).unwrap();

    // Paragraph 1 is "Executive Summary", empty spacer is skipped, so match is Paragraph 2.
    let out = run_ofg(&["-i", "--color", "never", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("vendor_review.docx"), "got: {stdout}");
    assert!(
        stdout.contains("[Paragraph 2] The total budget forecast for FY26 is $1.2M."),
        "got: {stdout}"
    );

    // Table row extraction.
    let out = run_ofg(&["--color", "never", "Engineering Allocation", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("[Paragraph 3] Department | Engineering Allocation"),
        "got: {stdout}"
    );

    // Header extraction.
    let out = run_ofg(&["--color", "never", "Confidential Header", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Confidential Header Banner"), "got: {stdout}");
}

#[test]
fn extracts_xlsx_all_sheets_with_sheet_and_row_context() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("model.xlsx"), build_sample_xlsx()).unwrap();

    let out = run_ofg(&["-i", "--color", "never", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("[Sheet: Q1, Row 14] Revenue | Q1 | 420000 | budget forecast"),
        "got: {stdout}"
    );
    assert!(
        stdout.contains("[Sheet: Summary, Row 3] Annual Total | budget forecast confirmed"),
        "got: {stdout}"
    );
}

#[test]
fn extracts_pptx_slides_and_separate_speaker_notes_with_scoped_context() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("all_hands.pptx"), build_sample_pptx()).unwrap();

    let out = run_ofg(
        &["-i", "-C", "1", "--color", "never", "budget forecast", "."],
        &dir,
    );
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("[Slide 3] Q1 Budget Forecast Overview"),
        "got: {stdout}"
    );
    assert!(
        stdout.contains("[Slide 3] Supporting metrics line"),
        "got: {stdout}"
    );
    assert!(
        stdout.contains("[Slide 3 Notes] Remind leadership that the budget forecast excludes capex."),
        "got: {stdout}"
    );
    // Context must not bleed from slide 2 into slide 3.
    assert!(
        !stdout.contains("Agenda Overview"),
        "context leaked across slides: {stdout}"
    );
}

#[test]
fn distinguishes_ooxml_from_generic_zip_and_detects_extensionless_large_ooxml() {
    let dir = TempDir::new().unwrap();

    // Generic ZIP containing a word/ folder but no [Content_Types].xml.
    let generic_zip = build_zip(&[("word/notes.txt", b"budget forecast inside generic zip")]);
    fs::write(dir.path().join("archive.zip"), generic_zip).unwrap();

    // Extensionless DOCX > 8 KiB so header-only sniffing isn't enough and seek+redetect runs.
    fs::write(dir.path().join("no_extension_doc"), build_sample_docx(true)).unwrap();

    // With --no-archives: generic zip is not descended; large extensionless DOCX still matches.
    let out = run_ofg(
        &["--no-archives", "-i", "--color", "never", "budget forecast", "."],
        &dir,
    );
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(stdout.contains("no_extension_doc"), "got: {stdout}");
    assert!(
        stdout.contains("[Paragraph 2] The total budget forecast for FY26 is $1.2M."),
        "got: {stdout}"
    );
    assert!(
        !stdout.contains("archive.zip"),
        "generic zip should not be searched with --no-archives: {stdout}"
    );
    assert!(stderr.is_empty(), "unexpected stderr: {stderr}");

    // With default settings (archive descent enabled): archive.zip is descended as a ZIP,
    // while large extensionless DOCX is still extracted as DOCX (not as a raw ZIP).
    let out = run_ofg(&["-i", "--color", "never", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(
        stdout.contains("archive.zip::word/notes.txt"),
        "generic zip should be descended as zip archive, got: {stdout}"
    );
    assert!(
        stdout.contains("[Paragraph 2] The total budget forecast for FY26 is $1.2M."),
        "got: {stdout}"
    );
    assert!(
        !stdout.contains("no_extension_doc::"),
        "extensionless DOCX must not be descended as raw zip: {stdout}"
    );
    assert!(stderr.is_empty(), "unexpected stderr: {stderr}");
}

#[test]
fn type_filters_docx_xlsx_pptx_office_and_list_formats() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("doc.docx"), build_sample_docx(false)).unwrap();
    fs::write(dir.path().join("sheet.xlsx"), build_sample_xlsx()).unwrap();
    fs::write(dir.path().join("deck.pptx"), build_sample_pptx()).unwrap();
    fs::write(dir.path().join("plain.txt"), "budget forecast in text\n").unwrap();

    let out = run_ofg(&["-i", "-l", "-t", "docx", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout.trim(), "doc.docx");

    let out = run_ofg(&["-i", "-l", "-t", "xlsx", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "sheet.xlsx");

    let out = run_ofg(&["-i", "-l", "-t", "pptx", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "deck.pptx");

    let out = run_ofg(&["-i", "-l", "-t", "office", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("doc.docx"));
    assert!(stdout.contains("sheet.xlsx"));
    assert!(stdout.contains("deck.pptx"));
    assert!(!stdout.contains("plain.txt"));

    let out = run_ofg(&["-i", "-l", "-T", "office", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "plain.txt");

    let out = run_ofg(&["-i", "-l", "-T", "xlsx", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("doc.docx"));
    assert!(stdout.contains("deck.pptx"));
    assert!(stdout.contains("plain.txt"));
    assert!(!stdout.contains("sheet.xlsx"));

    let out = run_ofg(&["--list-formats"], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("docx"));
    assert!(stdout.contains("xlsx"));
    assert!(stdout.contains("pptx"));
    assert!(stdout.contains("office"));
}

#[test]
fn corrupt_and_encrypted_ooxml_warn_under_verbose_without_crashing() {
    let dir = TempDir::new().unwrap();

    // Corrupt DOCX (garbage bytes)
    fs::write(dir.path().join("corrupt.docx"), b"not a valid zip file at all").unwrap();

    // Corrupt XLSX (ZIP missing xl/workbook.xml)
    let bad_xlsx = build_zip(&[("[Content_Types].xml", b"<Types/>")]);
    fs::write(dir.path().join("broken.xlsx"), bad_xlsx).unwrap();

    // Corrupt PPTX (malformed XML)
    let bad_pptx = build_zip(&[
        ("[Content_Types].xml", b"<Types/>"),
        ("ppt/presentation.xml", b"<p:presentation><unclosed"),
    ]);
    fs::write(dir.path().join("bad.pptx"), bad_pptx).unwrap();

    // Encrypted OOXML (OLE2 CFB with EncryptionInfo + EncryptedPackage)
    fs::write(dir.path().join("secret.docx"), build_encrypted_ooxml_cfb()).unwrap();
    fs::write(dir.path().join("secret.pptx"), build_encrypted_ooxml_cfb()).unwrap();

    // Without --verbose: clean exit code 1, no warnings on stderr.
    let out = run_ofg(&["-i", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stderr.is_empty(), "unexpected stderr: {}", String::from_utf8_lossy(&out.stderr));

    // With --verbose: still exits cleanly with warnings for each broken/encrypted file.
    let out = run_ofg(&["--verbose", "-i", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("ofg: warning:"), "got: {stderr}");
    assert!(stderr.contains("corrupt.docx"), "got: {stderr}");
    assert!(stderr.contains("broken.xlsx"), "got: {stderr}");
    assert!(stderr.contains("secret.docx"), "got: {stderr}");
    assert!(stderr.contains("secret.pptx"), "got: {stderr}");
    assert!(
        stderr.contains("password-protected") || stderr.contains("encrypted"),
        "expected encrypted OOXML warning, got: {stderr}"
    );

    // Valid sibling file still matches (exit code 0) despite corrupt/encrypted siblings.
    fs::write(dir.path().join("valid.docx"), build_sample_docx(false)).unwrap();
    let out = run_ofg(&["--verbose", "-i", "-l", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "valid.docx");
}
