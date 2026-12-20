# `ofg` Architecture

## High-Level Data Flow

```text
CLI (clap)
  │
  ▼
Parallel Directory Walker (ignore::WalkParallel)
  │  ├─ respects .gitignore, --hidden, -g/--glob, -t/--type
  ▼
Format Detector (magic bytes + extension)
  │
  ├──► Archive? (.zip, .7z, .rar)
  │      │  (depth <= max_archive_depth, entry <= max_entry_size, total <= max_archive_size)
  │      ▼
  │    Archive Descender (streaming entry reader) ──► recursive Format Detector (virtual path: a.zip::b.7z::doc.pdf)
  │
  └──► Document? (.txt, .html, .docx/.xlsx/.pptx, .doc/.xls/.ppt, .pdf)
         │
         ▼
       Extractor trait ──► Vec<ExtractedUnit> (Location + UTF-8 text)
         │
         ▼
       Search Engine (grep-regex + grep-searcher)
         │
         ▼
       Output Formatter (colored / plain / -l / -c / --json)
```

## Proposed Module Layout (`src/`)

```text
src/
├── main.rs              # Entry point, exit code mapping (0/1/2), panic/error boundary
├── cli.rs               # clap derive definitions & flag validation
├── config.rs            # Runtime SearchConfig derived from Cli
├── error.rs             # Fatal CliError vs non-fatal per-file FileWarning
├── detect.rs            # Magic-byte + extension format detection (OOXML vs ZIP, OLE2 sub-types)
├── search.rs            # grep-regex + grep-searcher integration over ExtractedUnit streams
├── output.rs            # Human-readable (colored/plain), -l, -c, --stats, --json (NDJSON)
├── cache.rs             # (Phase 6) Optional blake3-keyed extraction cache
├── extractor/
│   ├── mod.rs           # Extractor trait, ExtractedUnit, Location enum, dispatch
│   ├── text.rs          # Plain text + encoding_rs UTF-16/legacy codepage decoding
│   ├── html.rs          # html2text extraction
│   ├── ooxml.rs         # .docx, .xlsx, .pptx via office_oxide
│   ├── ole2.rs          # .doc, .xls, .ppt via office_oxide
│   └── pdf.rs           # .pdf via pdf_oxide
└── archive/
    ├── mod.rs           # VirtualPath (outer.zip::inner.7z::file), ArchiveLimits, dispatch
    ├── zip.rs           # .zip streaming reader via zip crate
    ├── sevenz.rs        # .7z reader via sevenz-rust2
    └── rar.rs           # .rar reader via unarc-rs
```

## Core Abstractions

### `Location` & `ExtractedUnit`

Instead of flattening an entire document into an undifferentiated blob of text, each extractor yields structured `ExtractedUnit`s:

```rust
pub enum Location {
    Line,                                      // Plain text / HTML (line numbers tracked by searcher)
    Page(u32),                                 // PDF pages (1-based)
    Slide { number: u32, is_notes: bool },     // PPT / PPTX slides and speaker notes
    SheetRow { sheet: String, row: u32 },      // XLS / XLSX sheet name + 1-based row
    Paragraph(u32),                            // DOC / DOCX section/paragraph unit
}

pub struct ExtractedUnit {
    pub location: Location,
    pub text: String,
}
```

`search.rs` runs `grep-regex` / `grep-searcher` over each `ExtractedUnit.text` so `-n`, `-A`, `-B`, and `-C` context stay scoped within a logical document unit (e.g., a single slide or page) rather than bleeding across unrelated slides or sheets.

### Format Detection (`detect.rs`)

Extension-only detection is insufficient for Office files and archives:
- **OOXML vs ZIP**: `.docx`, `.xlsx`, and `.pptx` all start with ZIP magic bytes (`PK\x03\x04`). `detect.rs` MUST classify known OOXML extensions (or inspect ZIP central directory for `[Content_Types].xml` + `word/` / `xl/` / `ppt/` when extension is missing/ambiguous) as Office documents so the archive descender does **not** recurse into them as raw `.zip` archives.
- **OLE2 / CFBF (`.doc`, `.xls`, `.ppt`)**: All share the Compound File Binary magic header (`\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1`). Disambiguate by extension first, falling back to CFB root stream names (`WordDocument`, `Workbook`/`Book`, `PowerPoint Document`).
- **PDF / 7z / RAR**: Detected by magic bytes (`%PDF-`, `7z\xBC\xAF\x27\x1C`, `Rar!\x1A\x07\x00` / `Rar!\x1A\x07\x01\x00`) with extension support.

## Verified Pure-Rust Crate Stack

Verified against crates.io (local toolchain `rustc 1.100.1`):

| Role | Crate | Version | License | Notes |
| :--- | :--- | :--- | :--- | :--- |
| CLI parsing | `clap` | `4.6.10` | MIT OR Apache-2.0 | `derive` feature |
| Parallel walk | `ignore` | `0.4.35` | Unlicense OR MIT | `.gitignore`-aware `WalkParallel` |
| Search engine | `grep-regex`, `grep-searcher`, `grep-printer` | `0.1.15` / `0.1.18` / `0.3.2` | Unlicense OR MIT | ripgrep core crates |
| MS Office (OOXML + OLE2) | `office_oxide` | `0.1.17` | MIT OR Apache-2.0 | Unified `.docx`/`.xlsx`/`.pptx`/`.doc`/`.xls`/`.ppt`; fallback candidates: `calamine` `0.40.0`, `undoc` `0.31.1` |
| PDF | `pdf_oxide` | `0.3.78` | MIT OR Apache-2.0 | Keep minimal features; **do not enable** `gpu` (`ort`) or `fips` (`aws-lc-rs`). Fallback: `pdf-extract` `0.12.1` |
| HTML | `html2text` | `0.17.4` | MIT | Pure-Rust HTML-to-text |
| Text encoding | `encoding_rs` | latest | MIT OR Apache-2.0 | UTF-16 / legacy codepages |
| ZIP archives | `zip` | `9.9.0` | MIT | Use pure-Rust `deflate-flate2` / `rust_backend` (avoid C `zlib` features) |
| 7z archives | `sevenz-rust2` | `0.28.0` | Apache-2.0 | Pure-Rust 7z (check `bzip2` feature; disable if C-backed) |
| RAR archives | `unarc-rs` | `0.8.1` | MIT OR Apache-2.0 | Pure-Rust RAR 1.3–7 + fallback archive formats |
| Phase 6 extras | `blake3`, `serde`, `serde_json`, `clap_complete` | latest | Permissive | Cache hashing, `--json`, shell completions |

### Pure-Rust Audit Policy

Before adding any dependency or enabling a crate feature:
1. Check `cargo tree -e features` to ensure no C/C++ `-sys` crates (`openssl-sys`, `libz-sys`, `bzip2-sys`, `ort-sys`) are pulled in.
2. Verify `cargo build --target x86_64-unknown-linux-musl` succeeds without a C cross-compiler or system libraries.

## Safety & Resilience Guardrails

- **Zip-Bomb / Archive-Bomb Protection**:
  - `max_archive_depth` (default `5`): stops infinite recursive archive nesting.
  - `max_entry_size` (default `100 MiB`): skips single archive entries whose uncompressed size exceeds the cap, using a bounded `Read::take(limit + 1)` wrapper (never trusting archive header sizes alone).
  - `max_archive_size` (default `500 MiB`): caps cumulative decompressed bytes read per top-level archive.
- **Memory Management**:
  - Stream archive entries one-by-one rather than extracting entire archives to disk or loading all entries into memory simultaneously.
- **Panic & Error Isolation**:
  - Complex binary/PDF parsers can encounter malformed real-world files. Wrap per-file extraction in `std::panic::catch_unwind` (at the worker boundary) and map errors/panics into non-fatal `FileWarning`s so a single corrupt file never crashes a directory search.
- **Output Synchronization**:
  - Parallel worker threads buffer formatted match output per file and flush atomically under a `Mutex<BufWriter<Stdout>>` so lines from concurrent files never interleave.
