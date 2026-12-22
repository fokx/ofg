use std::fmt::Write as _;
use std::fs;
use std::io::{Cursor, Write};
use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn ofg() -> Command {
    Command::new(env!("CARGO_BIN_EXE_ofg"))
}

fn run_ofg(args: &[&str], dir: &TempDir, cache_dir: &Path) -> Output {
    ofg()
        .args(args)
        .env("OFG_CACHE_DIR", cache_dir)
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

fn build_docx_with_text(text: &str) -> Vec<u8> {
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

    let document_xml = format!(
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
        ("word/document.xml", document_xml.as_bytes()),
    ])
}

fn build_sample_xlsx() -> Vec<u8> {
    let content_types = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
  <Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>
</Types>"#;

    let root_rels = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#;

    let workbook_rels = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>
</Relationships>"#;

    let workbook = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"
          xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets>
    <sheet name="Q1" sheetId="1" r:id="rId1"/>
  </sheets>
</workbook>"#;

    let shared_strings = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="1" uniqueCount="1">
  <si><t>budget forecast sheet</t></si>
</sst>"#;

    let sheet1 = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>
    <row r="1"><c r="A1" t="s"><v>0</v></c></row>
  </sheetData>
</worksheet>"#;

    build_zip(&[
        ("[Content_Types].xml", content_types),
        ("_rels/.rels", root_rels),
        ("xl/_rels/workbook.xml.rels", workbook_rels),
        ("xl/workbook.xml", workbook),
        ("xl/sharedStrings.xml", shared_strings),
        ("xl/worksheets/sheet1.xml", sheet1),
    ])
}

fn build_sample_pptx() -> Vec<u8> {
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

    let pres_rels = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/>
</Relationships>"#;

    let pres = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentation xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
                xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <p:sldIdLst>
    <p:sldId id="256" r:id="rId1"/>
  </p:sldIdLst>
</p:presentation>"#;

    let slide1 = br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"
       xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <p:cSld>
    <p:spTree>
      <p:sp>
        <p:txBody>
          <a:p><a:r><a:t>Q1 budget forecast deck</a:t></a:r></a:p>
        </p:txBody>
      </p:sp>
    </p:spTree>
  </p:cSld>
</p:sld>"#;

    build_zip(&[
        ("[Content_Types].xml", content_types),
        ("_rels/.rels", root_rels),
        ("ppt/_rels/presentation.xml.rels", pres_rels),
        ("ppt/presentation.xml", pres),
        ("ppt/slides/slide1.xml", slide1),
    ])
}

fn build_pdf(line: &str) -> Vec<u8> {
    let stream = format!("BT\n/F1 12 Tf\n1 0 0 1 72 720 Tm ({line}) Tj\nET\n");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [5 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{stream}endstream",
            stream.len()
        ),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents 4 0 R >>".to_owned(),
    ];

    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::with_capacity(objects.len());
    for (idx, body) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        let _ = writeln!(pdf, "{} 0 obj\n{body}\nendobj", idx + 1);
    }
    let xref_offset = pdf.len();
    let _ = writeln!(pdf, "xref\n0 {}", objects.len() + 1);
    pdf.push_str("0000000000 65535 f \n");
    for off in offsets {
        let _ = writeln!(pdf, "{off:010} 00000 n ");
    }
    let _ = writeln!(
        pdf,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF",
        objects.len() + 1
    );
    pdf.into_bytes()
}

fn count_json_files(dir: &Path) -> usize {
    let mut count = 0usize;
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            count += count_json_files(&path);
        } else if path.extension().and_then(|e| e.to_str()) == Some("json") {
            count += 1;
        }
    }
    count
}

#[test]
fn json_ndjson_emits_matches_warning_and_summary() {
    let dir = TempDir::new().unwrap();
    let cache_dir = TempDir::new().unwrap();

    fs::write(dir.path().join("notes.txt"), "intro\nbudget forecast note\n").unwrap();
    fs::write(
        dir.path().join("page.html"),
        "<html><body><p>budget forecast html</p></body></html>",
    )
    .unwrap();
    fs::write(
        dir.path().join("report.docx"),
        build_docx_with_text("budget forecast docx"),
    )
    .unwrap();
    fs::write(dir.path().join("model.xlsx"), build_sample_xlsx()).unwrap();
    fs::write(dir.path().join("deck.pptx"), build_sample_pptx()).unwrap();
    fs::write(
        dir.path().join("annual.pdf"),
        build_pdf("budget forecast pdf"),
    )
    .unwrap();

    let inner_zip = build_zip(&[("inner.txt", b"budget forecast nested\n")]);
    let outer_zip = build_zip(&[("inner.zip", &inner_zip)]);
    fs::write(dir.path().join("bundle.zip"), outer_zip).unwrap();

    // Corrupt docx should produce a warning event in NDJSON mode without aborting.
    fs::write(dir.path().join("corrupt.docx"), b"not a valid zip").unwrap();

    let out = run_ofg(
        &["--json", "--no-cache", "budget forecast", "."],
        &dir,
        cache_dir.path(),
    );
    assert_eq!(out.status.code(), Some(0));

    let stdout = String::from_utf8(out.stdout).unwrap();
    let events: Vec<Value> = stdout
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| serde_json::from_str::<Value>(l).expect("invalid JSON line"))
        .collect();

    assert!(!events.is_empty());

    let matches: Vec<&Value> = events
        .iter()
        .filter(|e| e["type"] == "match")
        .collect();
    let warnings: Vec<&Value> = events
        .iter()
        .filter(|e| e["type"] == "warning")
        .collect();
    let last = events.last().unwrap();

    assert_eq!(last["type"], "summary");
    assert_eq!(last["matches"].as_u64().unwrap() as usize, matches.len());
    assert!(last["elapsed_ms"].is_u64());
    assert_eq!(last["files_scanned"].as_u64().unwrap(), 8);
    assert_eq!(last["files_matched"].as_u64().unwrap(), 7);

    // Ensure every match event has valid submatch byte offsets inside `text`.
    for m in &matches {
        let text = m["text"].as_str().unwrap();
        let subs = m["submatches"].as_array().unwrap();
        assert!(!subs.is_empty());
        for s in subs {
            let start = s["start"].as_u64().unwrap() as usize;
            let end = s["end"].as_u64().unwrap() as usize;
            assert_eq!(&text[start..end], "budget forecast");
        }
    }

    // Check location shapes for each format.
    let find_match = |suffix: &str| {
        matches
            .iter()
            .find(|m| m["path"].as_str().unwrap().ends_with(suffix))
            .copied()
            .unwrap_or_else(|| panic!("missing match for {suffix}"))
    };

    let txt = find_match("notes.txt");
    assert_eq!(txt["format"], "txt");
    assert_eq!(txt["location"]["kind"], "line");
    assert_eq!(txt["line_number"], 2);

    let html = find_match("page.html");
    assert_eq!(html["format"], "html");
    assert_eq!(html["location"]["kind"], "line");

    let docx = find_match("report.docx");
    assert_eq!(docx["format"], "docx");
    assert_eq!(docx["location"]["kind"], "paragraph");
    assert_eq!(docx["location"]["number"], 1);

    let xlsx = find_match("model.xlsx");
    assert_eq!(xlsx["format"], "xlsx");
    assert_eq!(xlsx["location"]["kind"], "sheet_row");
    assert_eq!(xlsx["location"]["sheet"], "Q1");
    assert_eq!(xlsx["location"]["row"], 1);

    let pptx = find_match("deck.pptx");
    assert_eq!(pptx["format"], "pptx");
    assert_eq!(pptx["location"]["kind"], "slide");
    assert_eq!(pptx["location"]["number"], 1);
    assert_eq!(pptx["location"]["is_notes"], false);

    let pdf = find_match("annual.pdf");
    assert_eq!(pdf["format"], "pdf");
    assert_eq!(pdf["location"]["kind"], "page");
    assert_eq!(pdf["location"]["number"], 1);

    let nested = find_match("bundle.zip::inner.zip::inner.txt");
    assert_eq!(nested["format"], "txt");
    assert_eq!(nested["location"]["kind"], "line");

    assert!(warnings
        .iter()
        .any(|w| w["path"].as_str().unwrap().ends_with("corrupt.docx")));
}

#[test]
fn stats_flag_prints_summary_to_stderr() {
    let dir = TempDir::new().unwrap();
    let cache_dir = TempDir::new().unwrap();
    fs::write(dir.path().join("a.txt"), "needle one\nneedle two\n").unwrap();

    let out = run_ofg(&["--stats", "--no-cache", "needle", "."], &dir, cache_dir.path());
    assert_eq!(out.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("2 matches"));
    assert!(stderr.contains("1 matched files"));
    assert!(stderr.contains("1 files scanned"));
    assert!(stderr.contains("elapsed"));
}

#[test]
fn list_formats_and_completions_work_without_pattern() {
    let dir = TempDir::new().unwrap();
    let cache_dir = TempDir::new().unwrap();

    let out = run_ofg(&["--list-formats"], &dir, cache_dir.path());
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    for fmt in [
        "txt", "html", "docx", "xlsx", "pptx", "doc", "xls", "ppt", "pdf", "zip", "7z", "rar",
    ] {
        assert!(stdout.contains(fmt), "missing format {fmt} in output:\n{stdout}");
    }

    for shell in ["bash", "zsh", "fish"] {
        let out = run_ofg(&["--completions", shell], &dir, cache_dir.path());
        assert_eq!(out.status.code(), Some(0), "completions failed for {shell}");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains("ofg"), "completion script for {shell} missing 'ofg'");
        assert!(!stdout.trim().is_empty());
    }
}

#[test]
fn cache_populate_hit_invalidate_and_no_cache() {
    let dir = TempDir::new().unwrap();
    let cache_dir = TempDir::new().unwrap();

    let docx_path = dir.path().join("memo.docx");
    fs::write(&docx_path, build_docx_with_text("alpha forecast")).unwrap();
    fs::write(
        dir.path().join("page.html"),
        "<html><body><p>alpha html</p></body></html>",
    )
    .unwrap();

    // First run with --cache populates cache entries for both docx and html.
    let out1 = run_ofg(&["--cache", "--json", "alpha", "."], &dir, cache_dir.path());
    assert_eq!(out1.status.code(), Some(0));
    let count_after_first = count_json_files(cache_dir.path());
    assert_eq!(count_after_first, 2);

    // Second run with --cache hits existing entries and produces identical match text.
    let out2 = run_ofg(&["--cache", "--json", "alpha", "."], &dir, cache_dir.path());
    assert_eq!(out2.status.code(), Some(0));
    assert_eq!(count_json_files(cache_dir.path()), 2);

    let matches_from = |out: &Output| -> Vec<String> {
        let mut lines: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|v| v["type"] == "match")
            .map(|v| format!("{}:{}", v["path"], v["text"]))
            .collect();
        lines.sort();
        lines
    };
    assert_eq!(matches_from(&out1), matches_from(&out2));

    // Modify docx content -> cache must invalidate (old term no longer matches, new term matches).
    fs::write(&docx_path, build_docx_with_text("omega forecast")).unwrap();

    let out_old = run_ofg(&["--cache", "alpha", "memo.docx"], &dir, cache_dir.path());
    assert_eq!(out_old.status.code(), Some(1));

    let out_new = run_ofg(&["--cache", "omega", "memo.docx"], &dir, cache_dir.path());
    assert_eq!(out_new.status.code(), Some(0));
    assert_eq!(count_json_files(cache_dir.path()), 3);

    // --no-cache with a fresh directory must write zero cache files.
    let fresh_cache_dir = TempDir::new().unwrap();
    let out_nc = run_ofg(&["--no-cache", "omega", "memo.docx"], &dir, fresh_cache_dir.path());
    assert_eq!(out_nc.status.code(), Some(0));
    assert_eq!(count_json_files(fresh_cache_dir.path()), 0);
}
