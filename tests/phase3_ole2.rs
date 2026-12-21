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

/// Build a v3 CFB (512-byte sectors, miniStreamCutoffSize = 0 so every stream
/// uses normal FAT chains regardless of length).
fn build_cfb(entries: &[(&str, u8, &[u8])]) -> Vec<u8> {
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
    file[0..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    file[0x18..0x1A].copy_from_slice(&0x003Eu16.to_le_bytes()); // minor version
    file[0x1A..0x1C].copy_from_slice(&3u16.to_le_bytes()); // major version 3
    file[0x1C..0x1E].copy_from_slice(&0xFFFEu16.to_le_bytes()); // byte order
    file[0x1E..0x20].copy_from_slice(&9u16.to_le_bytes()); // 512-byte sectors
    file[0x20..0x22].copy_from_slice(&6u16.to_le_bytes()); // 64-byte mini-sectors
    file[0x2C..0x30].copy_from_slice(&1u32.to_le_bytes()); // FAT sector count
    file[0x30..0x34].copy_from_slice(&0u32.to_le_bytes()); // first dir sector
    file[0x38..0x3C].copy_from_slice(&0u32.to_le_bytes()); // miniStreamCutoffSize = 0
    file[0x3C..0x40].copy_from_slice(&END_OF_CHAIN.to_le_bytes());
    file[0x40..0x44].copy_from_slice(&0u32.to_le_bytes());
    file[0x44..0x48].copy_from_slice(&END_OF_CHAIN.to_le_bytes());
    file[0x48..0x4C].copy_from_slice(&0u32.to_le_bytes());
    file[0x4C..0x50].copy_from_slice(&1u32.to_le_bytes()); // DIFAT[0] = FAT sector 1
    for i in 1..109 {
        let off = 0x4C + i * 4;
        file[off..off + 4].copy_from_slice(&FREE_SECT.to_le_bytes());
    }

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
        buf[0x43] = 1; // black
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

/// Minimal valid Word 97-2003 `.doc` (compressed/8-bit piece table).
fn build_sample_doc(text: &str, extra_padding: bool) -> Vec<u8> {
    let text_bytes = text.as_bytes();
    let text_len = text_bytes.len() as u32;
    let text_fc: u32 = 1024;

    // Clx: 0x02 (Pcdt marker) + lcb (u32) + PlcPcd (2 CPs + 1 8-byte PCD = 16 bytes)
    let mut clx = Vec::new();
    clx.push(0x02u8);
    clx.extend_from_slice(&16u32.to_le_bytes());
    clx.extend_from_slice(&0u32.to_le_bytes()); // CP[0]
    clx.extend_from_slice(&text_len.to_le_bytes()); // CP[1]
    // PCD (8 bytes): info(u16) + fc(u32) + prm(u16)
    clx.extend_from_slice(&0u16.to_le_bytes());
    // Bit 30 marks compressed 8-bit text; lower 30 bits are byte offset * 2.
    let fc_compressed = (text_fc * 2) | 0x4000_0000;
    clx.extend_from_slice(&fc_compressed.to_le_bytes());
    clx.extend_from_slice(&0u16.to_le_bytes());

    let mut word_doc = vec![0u8; text_fc as usize + text_bytes.len()];
    word_doc[0..2].copy_from_slice(&0xA5ECu16.to_le_bytes()); // wIdent
    word_doc[2..4].copy_from_slice(&0x00C1u16.to_le_bytes()); // nFib (Word 97)
    word_doc[0x0A..0x0C].copy_from_slice(&(1u16 << 9).to_le_bytes()); // fWhichTblStm = 1Table
    word_doc[0x4C..0x50].copy_from_slice(&text_len.to_le_bytes()); // ccpText
    word_doc[0x01A2..0x01A6].copy_from_slice(&0u32.to_le_bytes()); // fcClx
    word_doc[0x01A6..0x01AA].copy_from_slice(&(clx.len() as u32).to_le_bytes()); // lcbClx
    word_doc[text_fc as usize..text_fc as usize + text_bytes.len()].copy_from_slice(text_bytes);

    if extra_padding {
        word_doc.resize(word_doc.len() + 12 * 1024, 0);
    }

    build_cfb(&[
        ("Root Entry", 5, &[]),
        ("WordDocument", 2, &word_doc),
        ("1Table", 2, &clx),
    ])
}

fn build_encrypted_doc() -> Vec<u8> {
    let mut word_doc = vec![0u8; 1024];
    word_doc[0..2].copy_from_slice(&0xA5ECu16.to_le_bytes());
    word_doc[2..4].copy_from_slice(&0x00C1u16.to_le_bytes());
    // Bit 8 = fEncrypted, Bit 9 = fWhichTblStm (1Table)
    word_doc[0x0A..0x0C].copy_from_slice(&((1u16 << 8) | (1u16 << 9)).to_le_bytes());
    build_cfb(&[
        ("Root Entry", 5, &[]),
        ("WordDocument", 2, &word_doc),
        ("1Table", 2, &[0u8; 16]),
    ])
}

fn biff_rec(rt: u16, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + data.len());
    out.extend_from_slice(&rt.to_le_bytes());
    out.extend_from_slice(&(data.len() as u16).to_le_bytes());
    out.extend_from_slice(data);
    out
}

fn biff_bof(dt: u16) -> Vec<u8> {
    let mut data = [0u8; 16];
    data[0..2].copy_from_slice(&0x0600u16.to_le_bytes()); // BIFF8
    data[2..4].copy_from_slice(&dt.to_le_bytes());
    biff_rec(0x0809, &data)
}

fn biff_label(row: u16, col: u16, text: &str) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(&row.to_le_bytes());
    data.extend_from_slice(&col.to_le_bytes());
    data.extend_from_slice(&0u16.to_le_bytes()); // xf
    data.extend_from_slice(&(text.len() as u16).to_le_bytes());
    data.push(0x00); // compressed 8-bit string
    data.extend_from_slice(text.as_bytes());
    biff_rec(0x0204, &data)
}

fn biff_number(row: u16, col: u16, value: f64) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(&row.to_le_bytes());
    data.extend_from_slice(&col.to_le_bytes());
    data.extend_from_slice(&0u16.to_le_bytes()); // xf
    data.extend_from_slice(&value.to_le_bytes());
    biff_rec(0x0203, &data)
}

fn biff_boundsheet(lb_ply_pos: u32, name: &str) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(&lb_ply_pos.to_le_bytes());
    data.push(0x00); // visible
    data.push(0x00); // worksheet
    data.push(name.len() as u8);
    data.push(0x00); // compressed 8-bit string
    data.extend_from_slice(name.as_bytes());
    biff_rec(0x0085, &data)
}

/// Minimal valid BIFF8 `.xls` with two sheets ("Q1" and "Summary").
fn build_sample_xls() -> Vec<u8> {
    let mut sheet1 = Vec::new();
    sheet1.extend(biff_bof(0x0010));
    sheet1.extend(biff_label(0, 0, "Metric"));
    sheet1.extend(biff_label(13, 0, "Revenue")); // 1-based Row 14
    sheet1.extend(biff_label(13, 1, "Q1"));
    sheet1.extend(biff_number(13, 2, 420000.0));
    sheet1.extend(biff_label(13, 3, "budget forecast"));
    sheet1.extend(biff_rec(0x000A, &[])); // EOF

    let mut sheet2 = Vec::new();
    sheet2.extend(biff_bof(0x0010));
    sheet2.extend(biff_label(2, 0, "Annual Total")); // 1-based Row 3
    sheet2.extend(biff_label(2, 1, "budget forecast confirmed"));
    sheet2.extend(biff_rec(0x000A, &[])); // EOF

    // Measure globals length using placeholder offsets, then fill exact lbPlyPos values.
    let placeholder = {
        let mut g = Vec::new();
        g.extend(biff_bof(0x0005));
        g.extend(biff_boundsheet(0, "Q1"));
        g.extend(biff_boundsheet(0, "Summary"));
        g.extend(biff_rec(0x000A, &[]));
        g.len() as u32
    };
    let sheet1_off = placeholder;
    let sheet2_off = sheet1_off + sheet1.len() as u32;

    let mut wb = Vec::new();
    wb.extend(biff_bof(0x0005));
    wb.extend(biff_boundsheet(sheet1_off, "Q1"));
    wb.extend(biff_boundsheet(sheet2_off, "Summary"));
    wb.extend(biff_rec(0x000A, &[])); // EOF
    wb.extend(sheet1);
    wb.extend(sheet2);

    build_cfb(&[("Root Entry", 5, &[]), ("Workbook", 2, &wb)])
}

fn build_encrypted_xls() -> Vec<u8> {
    let mut wb = Vec::new();
    wb.extend(biff_bof(0x0005));
    // FILEPASS (0x002F) signals encrypted BIFF8 workbook.
    wb.extend(biff_rec(0x002F, &[0u8; 6]));
    wb.extend(biff_rec(0x000A, &[]));
    build_cfb(&[("Root Entry", 5, &[]), ("Workbook", 2, &wb)])
}

fn ppt_rec(rec_type: u16, ver_inst: u16, data: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(8 + data.len());
    b.extend_from_slice(&ver_inst.to_le_bytes());
    b.extend_from_slice(&rec_type.to_le_bytes());
    b.extend_from_slice(&(data.len() as u32).to_le_bytes());
    b.extend_from_slice(data);
    b
}

fn ppt_textbox(text_type: u32, text: &str) -> Vec<u8> {
    let mut body = ppt_rec(0x0F9F, 0, &text_type.to_le_bytes()); // TextHeaderAtom
    body.extend(ppt_rec(0x0FA8, 0, text.as_bytes())); // TextBytesAtom
    ppt_rec(0xF00D, 0x000F, &body) // OfficeArtClientTextbox
}

fn ppt_slide(boxes: &[Vec<u8>]) -> Vec<u8> {
    let mut inner = Vec::new();
    for b in boxes {
        inner.extend_from_slice(b);
    }
    ppt_rec(0x03EE, 0x000F, &inner) // RT_SLIDE
}

/// Minimal valid legacy `.ppt` with 3 slides and speaker notes on slide 3.
fn build_sample_ppt() -> Vec<u8> {
    let mut stream = Vec::new();
    stream.extend(ppt_slide(&[ppt_textbox(0, "Intro Slide Title")]));
    stream.extend(ppt_slide(&[ppt_textbox(0, "Agenda Overview")]));
    stream.extend(ppt_slide(&[
        ppt_textbox(0, "Q1 Budget Forecast Overview\rSupporting metrics line"),
        ppt_textbox(2, "Remind leadership that the budget forecast excludes capex."),
    ]));
    build_cfb(&[("Root Entry", 5, &[]), ("PowerPoint Document", 2, &stream)])
}

fn build_encrypted_ppt() -> Vec<u8> {
    let slide = ppt_slide(&[ppt_textbox(0, "Secret Slide")]);
    // CurrentUserAtom (0x0FF6) with encrypted headerToken 0xF3D1C4DF at body offset 4.
    let mut cua = vec![0u8; 20];
    cua[0..4].copy_from_slice(&20u32.to_le_bytes()); // size
    cua[4..8].copy_from_slice(&0xF3D1_C4DFu32.to_le_bytes()); // encrypted headerToken
    let current_user = ppt_rec(0x0FF6, 0, &cua);
    build_cfb(&[
        ("Root Entry", 5, &[]),
        ("PowerPoint Document", 2, &slide),
        ("Current User", 2, &current_user),
    ])
}

#[test]
fn extracts_doc_paragraphs_with_location_prefix() {
    let dir = TempDir::new().unwrap();
    let doc_text = "Executive Summary\r\rThe total budget forecast for FY26 is $1.2M.\r";
    fs::write(dir.path().join("legacy_memo.doc"), build_sample_doc(doc_text, false)).unwrap();

    let out = run_ofg(&["-i", "--color", "never", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("legacy_memo.doc"), "got: {stdout}");
    assert!(
        stdout.contains("[Paragraph 2] The total budget forecast for FY26 is $1.2M."),
        "got: {stdout}"
    );
}

#[test]
fn extracts_xls_multiple_sheets_with_sheet_and_row_context() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("legacy_model.xls"), build_sample_xls()).unwrap();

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
fn extracts_ppt_slides_and_speaker_notes_with_scoped_context() {
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("legacy_deck.ppt"), build_sample_ppt()).unwrap();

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
    assert!(
        !stdout.contains("Agenda Overview"),
        "context leaked across slides: {stdout}"
    );
}

#[test]
fn detects_extensionless_and_large_ole2_files_by_magic_and_streams() {
    let dir = TempDir::new().unwrap();
    let doc_text = "Executive Summary\rBudget forecast in extensionless large doc\r";
    fs::write(
        dir.path().join("no_ext_large_doc"),
        build_sample_doc(doc_text, true),
    )
    .unwrap();
    fs::write(dir.path().join("no_ext_xls"), build_sample_xls()).unwrap();
    fs::write(dir.path().join("no_ext_ppt"), build_sample_ppt()).unwrap();

    // Unknown CFB container without Office streams must be skipped cleanly.
    let unknown_cfb = build_cfb(&[("Root Entry", 5, &[]), ("CustomStream", 2, b"budget forecast")]);
    fs::write(dir.path().join("unknown_cfb"), unknown_cfb).unwrap();

    let out = run_ofg(&["-i", "-l", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stdout.contains("no_ext_large_doc"), "got: {stdout}");
    assert!(stdout.contains("no_ext_xls"), "got: {stdout}");
    assert!(stdout.contains("no_ext_ppt"), "got: {stdout}");
    assert!(!stdout.contains("unknown_cfb"), "got: {stdout}");
    assert!(stderr.is_empty(), "unexpected stderr: {stderr}");
}

#[test]
fn type_filters_doc_xls_ppt_office_ole2_and_list_formats() {
    let dir = TempDir::new().unwrap();
    fs::write(
        dir.path().join("doc.doc"),
        build_sample_doc("budget forecast doc\r", false),
    )
    .unwrap();
    fs::write(dir.path().join("sheet.xls"), build_sample_xls()).unwrap();
    fs::write(dir.path().join("deck.ppt"), build_sample_ppt()).unwrap();
    fs::write(dir.path().join("plain.txt"), "budget forecast text\n").unwrap();

    let out = run_ofg(&["-i", "-l", "-t", "doc", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "doc.doc");

    let out = run_ofg(&["-i", "-l", "-t", "xls", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "sheet.xls");

    let out = run_ofg(&["-i", "-l", "-t", "ppt", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "deck.ppt");

    let out = run_ofg(&["-i", "-l", "-t", "ole2", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("doc.doc"), "got: {stdout}");
    assert!(stdout.contains("sheet.xls"), "got: {stdout}");
    assert!(stdout.contains("deck.ppt"), "got: {stdout}");
    assert!(!stdout.contains("plain.txt"), "got: {stdout}");

    let out = run_ofg(&["-i", "-l", "-t", "office", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("doc.doc"), "got: {stdout}");
    assert!(stdout.contains("sheet.xls"), "got: {stdout}");
    assert!(stdout.contains("deck.ppt"), "got: {stdout}");
    assert!(!stdout.contains("plain.txt"), "got: {stdout}");

    let out = run_ofg(&["-i", "-l", "-T", "office", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "plain.txt");

    let out = run_ofg(&["--list-formats"], &dir);
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("doc"), "got: {stdout}");
    assert!(stdout.contains("xls"), "got: {stdout}");
    assert!(stdout.contains("ppt"), "got: {stdout}");
    assert!(stdout.contains("ole2"), "got: {stdout}");
}

#[test]
fn corrupt_truncated_and_encrypted_ole2_warn_under_verbose_without_crashing() {
    let dir = TempDir::new().unwrap();

    fs::write(dir.path().join("corrupt.doc"), b"not a valid ole2 compound file").unwrap();

    let mut truncated_xls = build_sample_xls();
    truncated_xls.truncate(200);
    fs::write(dir.path().join("truncated.xls"), truncated_xls).unwrap();

    fs::write(dir.path().join("secret.doc"), build_encrypted_doc()).unwrap();
    fs::write(dir.path().join("secret.xls"), build_encrypted_xls()).unwrap();
    fs::write(dir.path().join("secret.ppt"), build_encrypted_ppt()).unwrap();

    // Without --verbose: clean exit code 1, empty stderr.
    let out = run_ofg(&["-i", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        out.stderr.is_empty(),
        "unexpected stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // With --verbose: still exits 1 cleanly, warning about each broken/encrypted file.
    let out = run_ofg(&["--verbose", "-i", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("ofg: warning:"), "got: {stderr}");
    assert!(stderr.contains("corrupt.doc"), "got: {stderr}");
    assert!(stderr.contains("truncated.xls"), "got: {stderr}");
    assert!(stderr.contains("secret.doc"), "got: {stderr}");
    assert!(stderr.contains("secret.xls"), "got: {stderr}");
    assert!(stderr.contains("secret.ppt"), "got: {stderr}");
    assert!(
        stderr.contains("encrypted") || stderr.contains("password-protected"),
        "expected encrypted warning, got: {stderr}"
    );

    // Valid sibling file still matches (exit code 0) despite broken/encrypted siblings.
    fs::write(
        dir.path().join("valid.doc"),
        build_sample_doc("budget forecast ok\r", false),
    )
    .unwrap();
    let out = run_ofg(&["--verbose", "-i", "-l", "budget forecast", "."], &dir);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "valid.doc");
}
