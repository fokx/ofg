# `ofg` (office-grep) — Planning Index

This directory contains the complete architectural, CLI, and phased execution plan for **`ofg`**, a self-contained Rust CLI grep tool for MS Office documents, PDFs, HTML/text files, and nested archives.

## Document Index

| Document | Description |
| :--- | :--- |
| [`ARCHITECTURE.md`](ARCHITECTURE.md) | System pipeline, Rust module structure, verified pure-Rust crate stack, format detection, and safety guardrails. |
| [`CLI_SPEC.md`](CLI_SPEC.md) | Command-line interface, flags, exit codes, location-annotated output examples, and NDJSON schema. |
| [`PHASES.md`](PHASES.md) | Step-by-step 6-phase implementation roadmap with dependencies, test/fixture strategies, exit criteria, and conversation starter prompts. |

## Design Principles

1. **Self-Contained Single Binary**
   - Zero external binaries (`pandoc`, `pdftotext`, `antiword`, `libreoffice`, `unrar`, `7z`) and no Haskell/Python/system C++ runtime dependencies.
   - Pure-Rust crate stack (avoiding C/C++ FFI or native ML runtimes) so `ofg` compiles cleanly into a portable static binary (e.g., `x86_64-unknown-linux-musl`).
2. **`ripgrep`-Familiar UX**
   - Familiar flags (`-i`, `-S`, `-F`, `-w`, `-n`, `-c`, `-l`, `-A/-B/-C`, `-g`, `-t`, `--hidden`, `--no-ignore`), `.gitignore`-aware parallel traversal, and standard grep exit codes (`0` match found, `1` no match, `2` error).
3. **Structured Location Context**
   - Matches report *where* inside a document they occurred: `[Slide 3]`, `[Slide 3 Notes]`, `[Sheet: Q1, Row 14]`, `[Page 7]`, and virtual archive paths like `reports/2026.zip::q1/archive.7z::deck.pptx`.
4. **Defensive Parsing**
   - Corrupt, truncated, or password-protected files emit a non-fatal warning (under `--verbose`) and never abort the overall search.
   - Archive descent enforces strict depth, per-entry byte, and total archive byte limits to prevent zip-bomb / decompression-bomb exhaustion.

## Phased Development Status

| Phase | Scope | Key Milestone | Status |
| :--- | :--- | :--- | :--- |
| **Phase 1** | Core CLI, Parallel Walker, Search Engine & Text/HTML | `ofg` binary searches `.txt` and `.html` with `ripgrep`-style output | Planned |
| **Phase 2** | Modern MS Office (OOXML: `.docx`, `.xlsx`, `.pptx`) | Structured extraction with `[Sheet: ..., Row ...]` and `[Slide ...]` | Planned |
| **Phase 3** | Legacy MS Office (OLE2/CFB: `.doc`, `.xls`, `.ppt`) | Magic-byte OLE2 stream detection & legacy binary text extraction | Planned |
| **Phase 4** | PDF Support (`.pdf`) | Pure-Rust per-page extraction with `[Page N]` context | Planned |
| **Phase 5** | Recursive Archive Descent (`.zip`, `.7z`, `.rar`) | Streaming/bounded nested archive traversal with virtual `::` paths | Planned |
| **Phase 6** | Extraction Cache, JSON/Context Polish & Static Build Audit | `blake3` cache, full `--json` NDJSON, `musl` static build verification | Planned |

## Explicit Non-Goals (v1)

- **OCR on scanned PDFs or embedded images**: `ofg` extracts embedded text streams only; optical character recognition is out of scope for v1.
- **Document editing or conversion**: `ofg` is strictly read-only search.
- **External adapter subprocesses**: Unlike `ripgrep-all`, `ofg` will not shell out to external converters.
- **Encrypted/DRM-protected document cracking**: Password-protected or DRM-locked files are gracefully skipped with a warning.
