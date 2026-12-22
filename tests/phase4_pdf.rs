use std::fmt::Write as _;
use std::fs;
use std::process::{Command, Output};

use tempfile::TempDir;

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

fn escape_pdf_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            _ => out.push(ch),
        }
    }
    out
}

/// Build a valid PDF 1.4 document with one or more pages and Helvetica text lines.
fn build_pdf(pages: &[&[&str]]) -> Vec<u8> {
    let mut objects: Vec<String> = Vec::new();
    // Object 1: Catalog
    objects.push("<< /Type /Catalog /Pages 2 0 R >>".to_owned());
    // Object 2: Pages (filled below once page object numbers are known)
    objects.push(String::new());
    // Object 3: Helvetica font
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned());

    let mut page_refs = Vec::new();
    for lines in pages {
        let content_obj_num = objects.len() + 1;
        let mut stream = String::from("BT\n/F1 12 Tf\n");
        let mut y = 720i32;
        for line in *lines {
            let escaped = escape_pdf_string(line);
            let _ = writeln!(stream, "1 0 0 1 72 {y} Tm ({escaped}) Tj");
            y -= 18;
        }
        stream.push_str("ET\n");
        objects.push(format!(
            "<< /Length {} >>\nstream\n{stream}endstream",
            stream.len()
        ));

        let page_obj_num = objects.len() + 1;
        page_refs.push(format!("{page_obj_num} 0 R"));
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {content_obj_num} 0 R >>"
        ));
    }

    objects[1] = format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        page_refs.join(" "),
        pages.len()
    );

    assemble_pdf(&objects, None)
}

/// Build a valid 1-page PDF with an empty content stream (simulating a scanned/image-only PDF).
fn build_empty_pdf() -> Vec<u8> {
    build_pdf(&[&[]])
}

/// Build a valid PDF structure with a `/Encrypt` dictionary whose user password is non-empty.
fn build_encrypted_pdf() -> Vec<u8> {
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>".to_owned(),
    ];
    let encrypt_obj_num = objects.len() + 1;
    // Standard Security Handler V1/R2 with non-matching /O and /U 32-byte hashes.
    let o_hex = "A".repeat(64);
    let u_hex = "B".repeat(64);
    objects.push(format!(
        "<< /Filter /Standard /V 1 /R 2 /O <{o_hex}> /U <{u_hex}> /P -4 >>"
    ));
    let trailer_extra = format!(
        " /Encrypt {encrypt_obj_num} 0 R /ID [<0123456789ABCDEF0123456789ABCDEF> <0123456789ABCDEF0123456789ABCDEF>]"
    );
    assemble_pdf(&objects, Some(&trailer_extra))
}

fn assemble_pdf(objects: &[String], trailer_extra: Option<&str>) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let mut offsets = Vec::with_capacity(objects.len());
    for (idx, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        let obj_num = idx + 1;
        out.extend_from_slice(format!("{obj_num} 0 obj\n{body}\nendobj\n").as_bytes());
    }

    let xref_offset = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }

    let extra = trailer_extra.unwrap_or("");
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R{extra} >>\nstartxref\n{xref_offset}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[test]
fn extracts_multipage_pdf_with_page_location_prefix() {
    let dir = TempDir::new().unwrap();
    let pdf = build_pdf(&[
        &[
            "Intro line on first page",
            "Budget forecast target for Q1",
            "Page one closing remark",
        ],
        &[
            "Second page header line",
            "Consolidated budget forecast summary",
            "Page two footnote",
        ],
    ]);
    fs::write(dir.path().join("annual_report.pdf"), pdf).unwrap();

    let out = run_ofg(&["-i", "-C", "1", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);

    assert!(stdout.contains("annual_report.pdf"), "got:\n{stdout}");
    assert!(
        stdout.contains("[Page 1] Intro line on first page"),
        "got:\n{stdout}"
    );
    assert!(
        stdout.contains("[Page 1] Budget forecast target for Q1"),
        "got:\n{stdout}"
    );
    assert!(
        stdout.contains("[Page 1] Page one closing remark"),
        "got:\n{stdout}"
    );
    assert!(
        stdout.contains("[Page 2] Second page header line"),
        "got:\n{stdout}"
    );
    assert!(
        stdout.contains("[Page 2] Consolidated budget forecast summary"),
        "got:\n{stdout}"
    );
    assert!(
        stdout.contains("[Page 2] Page two footnote"),
        "got:\n{stdout}"
    );

    // Ensure context stays scoped within each page.
    let single_ctx = run_ofg(&["-C", "1", "Consolidated", "."], &dir);
    assert_eq!(single_ctx.status.code(), Some(0));
    let single_stdout = String::from_utf8_lossy(&single_ctx.stdout);
    assert!(single_stdout.contains("[Page 2]"), "got:\n{single_stdout}");
    assert!(
        !single_stdout.contains("[Page 1]"),
        "context bled across pages:\n{single_stdout}"
    );
}

#[test]
fn detects_extensionless_pdf_by_magic_bytes() {
    let dir = TempDir::new().unwrap();
    let pdf = build_pdf(&[&["Magic byte PDF needle here"]]);
    fs::write(dir.path().join("pdf_without_ext"), pdf).unwrap();

    let out = run_ofg(&["needle", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("pdf_without_ext"), "got:\n{stdout}");
    assert!(
        stdout.contains("[Page 1] Magic byte PDF needle here"),
        "got:\n{stdout}"
    );
}

#[test]
fn type_filter_pdf_and_list_formats() {
    let dir = TempDir::new().unwrap();
    let pdf = build_pdf(&[&["shared token in pdf"]]);
    fs::write(dir.path().join("doc.pdf"), pdf).unwrap();
    fs::write(dir.path().join("notes.txt"), "shared token in txt\n").unwrap();

    let only_pdf = run_ofg(&["-t", "pdf", "-l", "shared token", "."], &dir);
    assert_eq!(only_pdf.status.code(), Some(0));
    let pdf_stdout = String::from_utf8_lossy(&only_pdf.stdout);
    assert!(pdf_stdout.contains("doc.pdf"), "got:\n{pdf_stdout}");
    assert!(!pdf_stdout.contains("notes.txt"), "got:\n{pdf_stdout}");

    let excl_pdf = run_ofg(&["-T", "pdf", "-l", "shared token", "."], &dir);
    assert_eq!(excl_pdf.status.code(), Some(0));
    let excl_stdout = String::from_utf8_lossy(&excl_pdf.stdout);
    assert!(!excl_stdout.contains("doc.pdf"), "got:\n{excl_stdout}");
    assert!(excl_stdout.contains("notes.txt"), "got:\n{excl_stdout}");

    let list = run_ofg(&["--list-formats"], &dir);
    assert_eq!(list.status.code(), Some(0));
    let list_stdout = String::from_utf8_lossy(&list.stdout);
    assert!(list_stdout.contains("pdf"), "got:\n{list_stdout}");
}

#[test]
fn scanned_empty_pdf_succeeds_without_warning() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("scanned.pdf"), build_empty_pdf()).unwrap();

    let out = run_ofg(&["--verbose", "missing", "."], &dir);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.trim().is_empty(),
        "expected no warnings for valid empty/scanned PDF, got:\n{stderr}"
    );
}

#[test]
fn corrupt_and_encrypted_pdfs_warn_under_verbose_without_crashing() {
    let dir = TempDir::new().unwrap();

    fs::write(dir.path().join("corrupt.pdf"), b"not a valid pdf file").unwrap();

    let mut truncated = build_pdf(&[&["truncated content"]]);
    truncated.truncate(64);
    fs::write(dir.path().join("truncated.pdf"), truncated).unwrap();

    fs::write(dir.path().join("secret.pdf"), build_encrypted_pdf()).unwrap();

    fs::write(
        dir.path().join("good.pdf"),
        build_pdf(&[&["surviving match token"]]),
    )
    .unwrap();

    let out = run_ofg(&["--verbose", "surviving match", "."], &dir);
    assert_eq!(out.status.code(), Some(0));

    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("good.pdf"), "got:\n{stdout}");
    assert!(
        stdout.contains("[Page 1] surviving match token"),
        "got:\n{stdout}"
    );

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("corrupt.pdf"),
        "expected warning for corrupt.pdf, got:\n{stderr}"
    );
    assert!(
        stderr.contains("secret.pdf"),
        "expected warning for secret.pdf, got:\n{stderr}"
    );
    // `truncated.pdf` may either warn or be leniently recovered with 0 text by pdf_oxide;
    // either way it must not panic or match garbage.
    assert!(!stdout.contains("truncated.pdf"), "got:\n{stdout}");
}
