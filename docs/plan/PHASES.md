# `ofg` Phased Implementation Plan

Each phase below is designed to be self-contained and executable in its own conversation. Keep `cargo test` green and dependency trees pure-Rust at the end of every phase.

---

## Phase 1: Core CLI, Parallel Walker, Search Engine & Text/HTML

### Goal & Scope
Bootstrap the `ofg` Cargo project, CLI parsing, `.gitignore`-aware parallel directory traversal, `grep-regex` / `grep-searcher` matching, synchronized colored/plain output, and extractors for plain text (`.txt`, etc.) and HTML (`.html`, `.htm`).

### Dependencies to Add
- `clap` (`4.6.10`, features = `["derive"]`)
- `ignore` (`0.4.35`)
- `grep-regex` (`0.1.15`)
- `grep-searcher` (`0.1.18`)
- `grep-printer` (`0.3.2`) or `termcolor` for clean custom location headers
- `html2text` (`0.17.4`)
- `encoding_rs`
- `tempfile` (dev-dependency for integration tests)

### Files to Create / Modify
- `Cargo.toml` (binary name `ofg`)
- `src/main.rs`, `src/cli.rs`, `src/config.rs`, `src/error.rs`
- `src/detect.rs` (initial text/HTML detection)
- `src/extractor/mod.rs`, `src/extractor/text.rs`, `src/extractor/html.rs`
- `src/search.rs`, `src/output.rs`
- `tests/phase1_text_html.rs`

### Implementation Notes & Pitfalls
- **Thread-safe output**: Buffer per-file results in each `ignore::WalkParallel` worker and flush under a `Mutex` so matches from different files never interleave.
- **Binary file skipping**: Skip unknown binary files (null-byte heuristic) when falling back to plain text.
- **Exit codes**: Ensure `0` on match, `1` on no match, `2` on invalid regex/CLI error.

### Test & Fixture Strategy
- Unit tests for `detect.rs`, `cli.rs`, and `text.rs` (including UTF-16 BOM decoding).
- Integration tests using `tempfile::TempDir` with `.txt`, `.html`, `.gitignore`, and binary files testing `-i`, `-F`, `-l`, `-c`, `-n`, and exit codes `0`/`1`/`2`.

### Exit Criteria
- [ ] `cargo build` produces `target/debug/ofg`.
- [ ] `ofg <pattern> <path>` searches `.txt` and `.html` in parallel, respects `.gitignore`, and supports `-i`, `-S`, `-F`, `-w`, `-n`, `-c`, `-l`, `-A/-B/-C`, `-g`, `-t`, `--hidden`, `--no-ignore`.
- [ ] `cargo test` passes with zero external tools.

### Starter Prompt for Next Conversation
> Read `docs/plan/README.md`, `docs/plan/ARCHITECTURE.md`, `docs/plan/CLI_SPEC.md`, and `docs/plan/PHASES.md`. Implement **Phase 1: Core CLI, Parallel Walker, Search Engine & Text/HTML** for `ofg`, verify all Phase 1 exit criteria, and ensure `cargo test` passes.

---

## Phase 2: Modern MS Office Formats (OOXML: `.docx`, `.xlsx`, `.pptx`)

### Goal & Scope
Add pure-Rust extraction for `.docx`, `.xlsx`, and `.pptx` with structured `Location` context (`[Paragraph N]`, `[Sheet: Name, Row N]`, `[Slide N]`, `[Slide N Notes]`) and OOXML-vs-ZIP disambiguation.

### Dependencies to Add
- `office_oxide` (`0.1.17`) — primary unified OOXML extractor
- (Dev-only or fallback if needed for test fixture generation: `zip` `9.9.0` with pure-Rust deflate)

### Files to Create / Modify
- `Cargo.toml`
- `src/detect.rs` (distinguish `.docx`/`.xlsx`/`.pptx` from generic `.zip` via extension + `[Content_Types].xml` check)
- `src/extractor/mod.rs`, `src/extractor/ooxml.rs`
- `src/output.rs` (format `Location::Paragraph`, `Location::SheetRow`, `Location::Slide`)
- `tests/phase2_ooxml.rs`

### Implementation Notes & Pitfalls
- **OOXML vs ZIP**: Never let OOXML files be treated as generic ZIPs.
- **Speaker notes & headers/footers**: Verify `office_oxide` extracts slide speaker notes in `.pptx` and all worksheets in `.xlsx`; if any gap is found, supplement or cross-check with `calamine` / `undoc`.
- **Type filters**: Wire `-t docx`, `-t xlsx`, `-t pptx`, and `-t office`.

### Test & Fixture Strategy
- Build minimal valid `.docx`, `.xlsx`, and `.pptx` fixtures programmatically in Rust test helpers (using `zip` in `[dev-dependencies]` to write minimal `[Content_Types].xml` + `word/document.xml`, `xl/sharedStrings.xml` + `xl/worksheets/sheet1.xml`, `ppt/slides/slide1.xml` + `ppt/notesSlides/notesSlide1.xml`) so tests require no external Office suite.

### Exit Criteria
- [ ] `ofg` extracts and searches `.docx`, `.xlsx`, and `.pptx` with accurate `[Paragraph N]`, `[Sheet: ..., Row ...]`, and `[Slide N]` / `[Slide N Notes]` prefixes.
- [ ] Corrupt/encrypted OOXML files emit a warning under `--verbose` and do not crash.
- [ ] `cargo test` passes.

### Starter Prompt for Next Conversation
> Read `docs/plan/README.md`, `docs/plan/ARCHITECTURE.md`, and `docs/plan/PHASES.md`. Implement **Phase 2: Modern MS Office Formats (OOXML: `.docx`, `.xlsx`, `.pptx`)**, verify all Phase 2 exit criteria, and ensure `cargo test` passes.

---

## Phase 3: Legacy MS Office Binary Formats (OLE2/CFB: `.doc`, `.xls`, `.ppt`)

### Goal & Scope
Add pure-Rust extraction for legacy 97–2003 binary MS Office formats (`.doc`, `.xls`, `.ppt`) using `office_oxide` and OLE2/CFB magic-byte + stream-name detection.

### Dependencies to Add
- Reuse `office_oxide` (`0.1.17`) already added in Phase 2 (verify legacy binary format support and feature flags).

### Files to Create / Modify
- `src/detect.rs` (OLE2 magic header `\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1` + stream disambiguation)
- `src/extractor/ole2.rs`
- `src/extractor/mod.rs`
- `tests/phase3_ole2.rs`

### Implementation Notes & Pitfalls
- **Panic isolation**: Legacy binary formats are complex; wrap per-file parsing in `std::panic::catch_unwind` and return a `FileWarning` on malformed/truncated OLE2 streams.
- **Encrypted / password-protected legacy files**: Detect encryption flags cleanly and skip with a warning rather than emitting garbage bytes.
- **Type filters**: Ensure `-t doc`, `-t xls`, `-t ppt`, and `-t office` include legacy formats.

### Test & Fixture Strategy
- Include minimal checked-in or programmatically constructed OLE2/CFB `.doc`, `.xls`, `.ppt` test fixtures (tiny valid binary files <10 KB) plus truncated/corrupt OLE2 negative test cases.

### Exit Criteria
- [ ] `ofg` searches `.doc`, `.xls`, and `.ppt` files in pure Rust with zero external tools.
- [ ] Truncated/corrupt/encrypted OLE2 files are handled gracefully without panicking.
- [ ] `cargo test` passes.

### Starter Prompt for Next Conversation
> Read `docs/plan/README.md`, `docs/plan/ARCHITECTURE.md`, and `docs/plan/PHASES.md`. Implement **Phase 3: Legacy MS Office Binary Formats (OLE2/CFB: `.doc`, `.xls`, `.ppt`)**, verify all Phase 3 exit criteria, and ensure `cargo test` passes.

---

## Phase 4: PDF Support (`.pdf`)

### Goal & Scope
Add pure-Rust PDF text extraction with per-page `Location::Page(u32)` context (`[Page N]`).

### Dependencies to Add
- `pdf_oxide` (`0.3.78`, `default-features = false` + minimal pure-Rust features; explicitly avoid `gpu` and `fips`)

### Files to Create / Modify
- `Cargo.toml`
- `src/detect.rs` (`%PDF-` magic bytes + `.pdf` extension)
- `src/extractor/pdf.rs`
- `src/extractor/mod.rs`
- `tests/phase4_pdf.rs`

### Implementation Notes & Pitfalls
- **Pure-Rust check**: Run `cargo tree` after adding `pdf_oxide` to confirm zero C/C++ or ONNX dependencies.
- **Per-page extraction**: Extract text page-by-page into `ExtractedUnit { location: Location::Page(n), ... }` so matches report `[Page N]`.
- **Scanned / encrypted PDFs**: Encrypted PDFs or PDFs with zero embedded text (scanned images) should not fail the search; emit a `--verbose` warning if encrypted.

### Test & Fixture Strategy
- Programmatically generate a minimal valid multi-page PDF byte stream in `tests/phase4_pdf.rs` (standard PDF 1.4 object table with two pages and `/FlateDecode` or plain text operators) plus a malformed PDF test case.

### Exit Criteria
- [ ] `ofg` extracts and searches multi-page `.pdf` files with `[Page N]` output.
- [ ] `-t pdf` works and `cargo tree` shows zero C/C++ dependencies.
- [ ] `cargo test` passes.

### Starter Prompt for Next Conversation
> Read `docs/plan/README.md`, `docs/plan/ARCHITECTURE.md`, and `docs/plan/PHASES.md`. Implement **Phase 4: PDF Support (`.pdf`)**, verify all Phase 4 exit criteria, and ensure `cargo test` passes.

---

## Phase 5: Recursive Archive Descent (`.zip`, `.7z`, `.rar`)

### Goal & Scope
Add recursive, bounded, pure-Rust archive descent into `.zip`, `.7z`, and `.rar` files (including nested combinations like `.zip` -> `.7z` -> `.pptx`), reporting virtual paths with `::`.

### Dependencies to Add
- `zip` (`9.9.0`, pure-Rust `deflate-flate2` / `rust_backend`, `default-features = false`)
- `sevenz-rust2` (`0.28.0`, verify pure-Rust features)
- `unarc-rs` (`0.8.1`, pure-Rust RAR 1.3–7)

### Files to Create / Modify
- `Cargo.toml`
- `src/cli.rs`, `src/config.rs` (`--no-archives`, `--max-archive-depth`, `--max-entry-size`, `--max-archive-size`)
- `src/archive/mod.rs`, `src/archive/zip.rs`, `src/archive/sevenz.rs`, `src/archive/rar.rs`
- `src/detect.rs` (magic bytes for ZIP, 7z, RAR4/RAR5, while keeping OOXML out of archive descent)
- `src/search.rs`, `src/output.rs` (virtual path formatting `outer.zip::inner.7z::doc.pdf`)
- `tests/phase5_archives.rs`

### Implementation Notes & Pitfalls
- **Zip-bomb protection**: Enforce `Read::take(max_entry_size + 1)` on every entry stream, track cumulative bytes per top-level archive (`max_archive_size`), and enforce `depth <= max_archive_depth`.
- **Encrypted archives/entries**: Skip password-protected entries/archives with a `--verbose` warning.
- **Streaming**: Process one archive entry at a time so memory stays bounded.

### Test & Fixture Strategy
- Programmatically construct nested `.zip` and `.7z` archives in tests (containing `.txt`, `.docx`, `.pdf`).
- Include minimal checked-in `.rar` fixture(s) and a synthetic zip-bomb / depth-limit test case.

### Exit Criteria
- [ ] `ofg` descends into `.zip`, `.7z`, and `.rar` (including nested archives) and prints `a.zip::b.7z::c.docx` paths.
- [ ] `--no-archives`, `--max-archive-depth`, `--max-entry-size`, and `--max-archive-size` are enforced and tested.
- [ ] `cargo test` passes.

### Starter Prompt for Next Conversation
> Read `docs/plan/README.md`, `docs/plan/ARCHITECTURE.md`, and `docs/plan/PHASES.md`. Implement **Phase 5: Recursive Archive Descent (`.zip`, `.7z`, `.rar`)**, verify all Phase 5 exit criteria, and ensure `cargo test` passes.

---

## Phase 6: Extraction Cache, JSON/Context Polish, Static Build Audit & Benchmarks

### Goal & Scope
Add `--json` NDJSON output, `--stats`, `--list-formats`, optional `blake3`-keyed extraction cache (`--cache` / `--no-cache`), shell completions, and perform a full static-build (`musl`) and pure-Rust dependency audit.

### Dependencies to Add
- `blake3`, `serde`, `serde_json`, `dirs`, `clap_complete`

### Files to Create / Modify
- `Cargo.toml`
- `src/cache.rs`
- `src/output.rs` (complete `--json` NDJSON schema & `--stats`)
- `src/cli.rs` (`--list-formats`, `--cache`, `--no-cache`, `--completions <SHELL>`)
- `tests/phase6_json_cache.rs`

### Implementation Notes & Pitfalls
- **Cache invalidation**: Key cache entries on `(blake3(file_bytes), extractor_version)` or `(canonical_path, len, mtime, extractor_version)` so stale extractions are never served.
- **Static build audit**: Run `cargo tree` to verify zero `-sys` / C libraries, and test `cargo build --release --target x86_64-unknown-linux-musl` (if target is installed) + `ldd target/release/ofg`.

### Test & Fixture Strategy
- Integration tests validating `--json` NDJSON parsing (`match`, `warning`, `summary` events) and cache hit/invalidation behavior.

### Exit Criteria
- [ ] `--json`, `--stats`, `--list-formats`, and `--cache` / `--no-cache` work end-to-end.
- [ ] Dependency tree is audited as pure Rust (`ldd` shows no external PDF/Office/archive shared libraries).
- [ ] `cargo test` passes completely.

### Starter Prompt for Next Conversation
> Read `docs/plan/README.md`, `docs/plan/ARCHITECTURE.md`, `docs/plan/CLI_SPEC.md`, and `docs/plan/PHASES.md`. Implement **Phase 6: Extraction Cache, JSON/Context Polish, Static Build Audit & Benchmarks**, verify all Phase 6 exit criteria, and ensure `cargo test` passes.
