use std::fs;
use std::io::{Cursor, Write};
use std::process::{Command, Output};

use sevenz_rust2::{encoder_options::AesEncoderOptions, ArchiveEntry, ArchiveWriter, Password};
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

fn build_7z(entries: &[(&str, &[u8])], password: Option<&str>) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = ArchiveWriter::new(&mut cursor).unwrap();
        if let Some(pwd) = password {
            writer.set_content_methods(vec![AesEncoderOptions::new(Password::from(pwd)).into()]);
            writer.set_encrypt_header(true);
        }
        for (name, content) in entries {
            let entry = ArchiveEntry::new_file(name);
            writer
                .push_archive_entry(entry, Some(Cursor::new(*content)))
                .unwrap();
        }
        writer.finish().unwrap();
    }
    cursor.into_inner()
}

fn build_rar(
    version: rars::ArchiveVersion,
    entries: &[(&str, &[u8])],
    password: Option<&[u8]>,
    header_encryption: bool,
) -> Vec<u8> {
    let mut builder = rars::Builder::new(version);
    if let Some(pwd) = password {
        builder = builder
            .password(Some(pwd.to_vec()))
            .header_encryption(header_encryption);
    }
    for (name, content) in entries {
        builder
            .add_bytes(name.as_bytes().to_vec(), content.to_vec(), None, None)
            .unwrap();
    }
    builder.to_bytes().unwrap()
}

fn build_sample_docx(text: &str) -> Vec<u8> {
    let content_types = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#;

    let root_rels = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

    let doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    <w:p><w:r><w:t>{text}</w:t></w:r></w:p>
  </w:body>
</w:document>"#
    );

    build_zip(&[
        ("[Content_Types].xml", content_types),
        ("_rels/.rels", root_rels),
        ("word/document.xml", doc_xml.as_bytes()),
    ])
}

fn build_sample_pptx(slide_text: &str) -> Vec<u8> {
    let content_types = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>
  <Override PartName="/ppt/slides/slide1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>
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
  </p:sldIdLst>
</p:presentation>"#;

    let pres_rels = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>
</Relationships>"#;

    let slide1 = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
       xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld><p:spTree>
    <p:sp><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>{slide_text}</a:t></a:r></a:p></p:txBody></p:sp>
  </p:spTree></p:cSld>
</p:sld>"#
    );

    build_zip(&[
        ("[Content_Types].xml", content_types),
        ("_rels/.rels", root_rels),
        ("ppt/presentation.xml", presentation_xml),
        ("ppt/_rels/presentation.xml.rels", pres_rels),
        ("ppt/slides/slide1.xml", slide1.as_bytes()),
    ])
}

fn build_sample_pdf(page_text: &str) -> Vec<u8> {
    let stream_body = format!("BT /F1 12 Tf 72 720 Td ({page_text}) Tj ET");
    let mut pdf = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n");

    let mut offsets = vec![0usize];
    let mut push_obj = |num: usize, body: &str| {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{num} 0 obj\n{body}\nendobj\n").as_bytes());
    };

    push_obj(1, "<< /Type /Catalog /Pages 2 0 R >>");
    push_obj(2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    push_obj(
        3,
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>",
    );
    push_obj(4, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>");
    push_obj(
        5,
        &format!(
            "<< /Length {} >>\nstream\n{}\nendstream",
            stream_body.len(),
            stream_body
        ),
    );

    let xref_offset = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n", offsets.len()).as_bytes());
    pdf.extend_from_slice(b"0000000000 65535 f \n");
    for off in &offsets[1..] {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            offsets.len()
        )
        .as_bytes(),
    );
    pdf
}

#[test]
fn searches_single_level_zip_7z_and_rar_archives() {
    let dir = TempDir::new().unwrap();

    let docx = build_sample_docx("quarterly budget forecast in docx");
    let pptx = build_sample_pptx("budget forecast slide overview");
    let pdf = build_sample_pdf("budget forecast annual pdf");

    let zip_bytes = build_zip(&[
        ("notes/readme.txt", b"budget forecast in zip txt\n"),
        ("docs/plan.docx", &docx),
        ("reports/annual.pdf", &pdf),
    ]);
    let sevenz_bytes = build_7z(&[("memo.txt", b"budget forecast in 7z txt\n"), ("deck.pptx", &pptx)], None);
    let rar4_bytes = build_rar(
        rars::ArchiveVersion::Rar29,
        &[("legacy.txt", b"budget forecast in rar4 txt\n")],
        None,
        false,
    );
    let rar5_bytes = build_rar(
        rars::ArchiveVersion::Rar50,
        &[("modern.txt", b"budget forecast in rar5 txt\n"), ("plan.docx", &docx)],
        None,
        false,
    );

    fs::write(dir.path().join("bundle.zip"), zip_bytes).unwrap();
    fs::write(dir.path().join("bundle.7z"), sevenz_bytes).unwrap();
    fs::write(dir.path().join("legacy.rar"), rar4_bytes).unwrap();
    fs::write(dir.path().join("modern.rar"), rar5_bytes).unwrap();

    let out = run_ofg(&["-i", "--color", "never", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);

    assert!(stdout.contains("bundle.zip::notes/readme.txt"), "got: {stdout}");
    assert!(stdout.contains("bundle.zip::docs/plan.docx"), "got: {stdout}");
    assert!(stdout.contains("[Paragraph 1] quarterly budget forecast in docx"), "got: {stdout}");
    assert!(stdout.contains("bundle.zip::reports/annual.pdf"), "got: {stdout}");
    assert!(stdout.contains("[Page 1]"), "got: {stdout}");

    assert!(stdout.contains("bundle.7z::memo.txt"), "got: {stdout}");
    assert!(stdout.contains("bundle.7z::deck.pptx"), "got: {stdout}");
    assert!(stdout.contains("[Slide 1] budget forecast slide overview"), "got: {stdout}");

    assert!(stdout.contains("legacy.rar::legacy.txt"), "got: {stdout}");
    assert!(stdout.contains("modern.rar::modern.txt"), "got: {stdout}");
    assert!(stdout.contains("modern.rar::plan.docx"), "got: {stdout}");

    // Verify -l and -c modes on virtual archive paths.
    let out = run_ofg(&["-i", "-l", "budget forecast", "bundle.7z"], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("bundle.7z::memo.txt"), "got: {stdout}");
    assert!(stdout.contains("bundle.7z::deck.pptx"), "got: {stdout}");

    let out = run_ofg(&["-i", "-c", "budget forecast", "legacy.rar"], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "legacy.rar::legacy.txt:1"
    );
}

#[test]
fn searches_nested_archives_with_virtual_paths() {
    let dir = TempDir::new().unwrap();

    let docx = build_sample_docx("nested needle inside docx");
    let pptx = build_sample_pptx("nested needle inside pptx");

    let inner_rar = build_rar(
        rars::ArchiveVersion::Rar50,
        &[("deck.pptx", &pptx)],
        None,
        false,
    );
    let middle_7z = build_7z(
        &[("inner.rar", &inner_rar), ("c.docx", &docx)],
        None,
    );
    let outer_zip = build_zip(&[("exports/middle.7z", &middle_7z)]);
    fs::write(dir.path().join("outer.zip"), outer_zip).unwrap();

    let out = run_ofg(&["-i", "--color", "never", "nested needle", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);

    assert!(
        stdout.contains("outer.zip::exports/middle.7z::c.docx"),
        "got: {stdout}"
    );
    assert!(
        stdout.contains("[Paragraph 1] nested needle inside docx"),
        "got: {stdout}"
    );
    assert!(
        stdout.contains("outer.zip::exports/middle.7z::inner.rar::deck.pptx"),
        "got: {stdout}"
    );
    assert!(
        stdout.contains("[Slide 1] nested needle inside pptx"),
        "got: {stdout}"
    );
}

#[test]
fn enforces_no_archives_and_max_archive_depth() {
    let dir = TempDir::new().unwrap();

    let level2_zip = build_zip(&[("deep.txt", b"needle at depth 2\n")]);
    let level1_zip = build_zip(&[
        ("shallow.txt", b"needle at depth 1\n"),
        ("nested.zip", &level2_zip),
    ]);
    fs::write(dir.path().join("top.zip"), level1_zip).unwrap();

    // --no-archives skips all archive descent.
    let out = run_ofg(&["--no-archives", "needle", "."], &dir);
    assert_eq!(out.status.code(), Some(1));

    // --max-archive-depth 0 skips even top-level archives with a --verbose warning.
    let out = run_ofg(
        &["--verbose", "--max-archive-depth", "0", "needle", "."],
        &dir,
    );
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("depth"), "expected depth warning, got: {stderr}");

    // --max-archive-depth 1 matches depth 1 only and warns on depth 2.
    let out = run_ofg(
        &["--verbose", "--max-archive-depth", "1", "-l", "needle", "."],
        &dir,
    );
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stdout.contains("top.zip::shallow.txt"), "got: {stdout}");
    assert!(!stdout.contains("deep.txt"), "depth 2 should be skipped: {stdout}");
    assert!(stderr.contains("top.zip::nested.zip"), "got: {stderr}");
    assert!(stderr.contains("depth"), "got: {stderr}");

    // --max-archive-depth 2 matches both.
    let out = run_ofg(
        &["--max-archive-depth", "2", "-l", "needle", "."],
        &dir,
    );
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("top.zip::shallow.txt"), "got: {stdout}");
    assert!(stdout.contains("top.zip::nested.zip::deep.txt"), "got: {stdout}");
}

#[test]
fn enforces_max_entry_size_and_max_archive_size() {
    let dir = TempDir::new().unwrap();

    let mut big = vec![b'A'; 4096];
    big.extend_from_slice(b"\nneedle in big\n");
    let small = b"needle in small\n";

    let zip_bytes = build_zip(&[("big.txt", &big), ("small.txt", small)]);
    fs::write(dir.path().join("bomb.zip"), zip_bytes).unwrap();

    // Entry limit skips big.txt while small.txt still matches.
    let out = run_ofg(
        &["--verbose", "--max-entry-size", "1K", "-l", "needle", "bomb.zip"],
        &dir,
    );
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stdout.trim(), "bomb.zip::small.txt");
    assert!(stderr.contains("big.txt"), "got: {stderr}");
    assert!(stderr.contains("limit"), "got: {stderr}");

    // Cumulative archive size limit stops after exhausting budget.
    let chunk1 = vec![b'1'; 600];
    let mut chunk2 = vec![b'2'; 600];
    chunk2.extend_from_slice(b"\nneedle in chunk2\n");
    let budget_zip = build_zip(&[("first.txt", &chunk1), ("second.txt", &chunk2)]);
    fs::write(dir.path().join("budget.zip"), budget_zip).unwrap();

    let out = run_ofg(
        &[
            "--verbose",
            "--max-entry-size",
            "10K",
            "--max-archive-size",
            "1K",
            "needle",
            "budget.zip",
        ],
        &dir,
    );
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("archive size limit"), "got: {stderr}");

    // Invalid size flag exits with code 2.
    let out = run_ofg(&["--max-entry-size", "not-a-size", "needle", "."], &dir);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn corrupt_and_encrypted_archives_warn_under_verbose_without_crashing() {
    let dir = TempDir::new().unwrap();

    fs::write(dir.path().join("corrupt.zip"), b"PK\x03\x04not a valid zip").unwrap();
    fs::write(dir.path().join("corrupt.7z"), b"7z\xBC\xAF\x27\x1Ccorrupt").unwrap();
    fs::write(dir.path().join("corrupt.rar"), b"Rar!\x1A\x07\x01\x00corrupt").unwrap();

    let enc_7z = build_7z(&[("secret.txt", b"needle inside enc 7z")], Some("pw"));
    let enc_rar_entries = build_rar(
        rars::ArchiveVersion::Rar50,
        &[("secret.txt", b"needle inside enc rar")],
        Some(b"pw"),
        false,
    );
    let enc_rar_headers = build_rar(
        rars::ArchiveVersion::Rar50,
        &[("secret.txt", b"needle inside enc rar hdr")],
        Some(b"pw"),
        true,
    );
    fs::write(dir.path().join("enc.7z"), enc_7z).unwrap();
    fs::write(dir.path().join("enc_entries.rar"), enc_rar_entries).unwrap();
    fs::write(dir.path().join("enc_headers.rar"), enc_rar_headers).unwrap();

    // Without --verbose: clean exit 1, empty stderr.
    let out = run_ofg(&["needle", "."], &dir);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        out.stderr.is_empty(),
        "unexpected stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // With --verbose: warnings emitted for corrupt and encrypted archives.
    let out = run_ofg(&["--verbose", "needle", "."], &dir);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("corrupt.zip"), "got: {stderr}");
    assert!(stderr.contains("corrupt.7z"), "got: {stderr}");
    assert!(stderr.contains("corrupt.rar"), "got: {stderr}");
    assert!(stderr.contains("enc.7z"), "got: {stderr}");
    assert!(stderr.contains("enc_entries.rar"), "got: {stderr}");
    assert!(stderr.contains("enc_headers.rar"), "got: {stderr}");
    assert!(
        stderr.contains("password-protected") || stderr.contains("encrypted"),
        "expected encryption warning, got: {stderr}"
    );

    // Valid sibling file still matches (exit code 0).
    let valid_zip = build_zip(&[("ok.txt", b"needle in valid zip\n")]);
    fs::write(dir.path().join("valid.zip"), valid_zip).unwrap();
    let out = run_ofg(&["--verbose", "-l", "needle", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "valid.zip::ok.txt");
}

#[test]
fn type_filters_for_archives_and_list_formats() {
    let dir = TempDir::new().unwrap();

    let docx = build_sample_docx("needle inside archived docx");
    fs::write(
        dir.path().join("a.zip"),
        build_zip(&[("note.txt", b"needle in zip\n"), ("doc.docx", &docx)]),
    )
    .unwrap();
    fs::write(
        dir.path().join("b.7z"),
        build_7z(&[("note.txt", b"needle in 7z\n")], None),
    )
    .unwrap();
    fs::write(
        dir.path().join("c.rar"),
        build_rar(
            rars::ArchiveVersion::Rar50,
            &[("note.txt", b"needle in rar\n")],
            None,
            false,
        ),
    )
    .unwrap();
    fs::write(dir.path().join("plain.txt"), "needle in plain\n").unwrap();

    // -t zip searches only entries inside .zip.
    let out = run_ofg(&["-l", "-t", "zip", "needle", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("a.zip::note.txt"), "got: {stdout}");
    assert!(stdout.contains("a.zip::doc.docx"), "got: {stdout}");
    assert!(!stdout.contains("b.7z"), "got: {stdout}");
    assert!(!stdout.contains("c.rar"), "got: {stdout}");
    assert!(!stdout.contains("plain.txt"), "got: {stdout}");

    // -t 7z
    let out = run_ofg(&["-l", "-t", "7z", "needle", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "b.7z::note.txt");

    // -t rar
    let out = run_ofg(&["-l", "-t", "rar", "needle", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "c.rar::note.txt");

    // -t archive searches all archives and skips loose plain.txt.
    let out = run_ofg(&["-l", "-t", "archive", "needle", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("a.zip::note.txt"), "got: {stdout}");
    assert!(stdout.contains("b.7z::note.txt"), "got: {stdout}");
    assert!(stdout.contains("c.rar::note.txt"), "got: {stdout}");
    assert!(!stdout.contains("plain.txt"), "got: {stdout}");

    // -T archive excludes all archives and leaves plain.txt.
    let out = run_ofg(&["-l", "-T", "archive", "needle", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "plain.txt");

    // -T zip excludes .zip only.
    let out = run_ofg(&["-l", "-T", "zip", "needle", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(!stdout.contains("a.zip"), "got: {stdout}");
    assert!(stdout.contains("b.7z::note.txt"), "got: {stdout}");
    assert!(stdout.contains("c.rar::note.txt"), "got: {stdout}");
    assert!(stdout.contains("plain.txt"), "got: {stdout}");

    // -t docx finds .docx inside .zip!
    let out = run_ofg(&["-l", "-t", "docx", "needle", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "a.zip::doc.docx");

    // --list-formats mentions zip, 7z, rar, archive.
    let out = run_ofg(&["--list-formats"], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("zip"), "got: {stdout}");
    assert!(stdout.contains("7z"), "got: {stdout}");
    assert!(stdout.contains("rar"), "got: {stdout}");
    assert!(stdout.contains("archive"), "got: {stdout}");
}
