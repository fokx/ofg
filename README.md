# `ofg` — office-grep

**`ofg`** (`office-grep`) is a fast, self-contained, single-binary Rust CLI tool for searching text inside Microsoft Office documents (`.doc`, `.docx`, `.xls`, `.xlsx`, `.ppt`, `.pptx`), common document formats (`.pdf`, `.html`, `.txt`), and nested archives (`.zip`, `.7z`, `.rar`).

Inspired by `ripgrep` (`rg`) and `ripgrep-all` (`rga`), `ofg` is designed to be **completely self-contained**: zero external runtime tools (`pandoc`, `pdftotext`, `libreoffice`, `unrar`, `7z`) and pure-Rust crates for easy static compilation and zero-setup distribution.

## Supported Formats (Planned)

| Category | Extensions | Planned Phase | Pure-Rust Engine |
| :--- | :--- | :--- | :--- |
| Plain Text | `.txt`, `.md`, `.csv`, `.log`, etc. | Phase 1 | `grep-searcher` + `encoding_rs` |
| HTML | `.html`, `.htm`, `.xhtml` | Phase 1 | `html2text` |
| Modern MS Office (OOXML) | `.docx`, `.xlsx`, `.pptx` | Phase 2 | `office_oxide` |
| Legacy MS Office (OLE2/CFB) | `.doc`, `.xls`, `.ppt` | Phase 3 | `office_oxide` |
| PDF | `.pdf` | Phase 4 | `pdf_oxide` |
| Archives (Recursive) | `.zip`, `.7z`, `.rar` | Phase 5 | `zip`, `sevenz-rust2`, `unarc-rs` |

## Planning Documentation

All design, architecture, CLI specification, and phased implementation plans live under [`docs/plan/`](docs/plan/README.md):

- [Plan Overview & Design Principles](docs/plan/README.md) — Goals, non-goals, design principles, and phase status tracker.
- [Architecture](docs/plan/ARCHITECTURE.md) — Data-flow pipeline, module layout, pure-Rust crate stack, and safety guardrails.
- [CLI Specification](docs/plan/CLI_SPEC.md) — Flags, exit codes, output formatting, virtual archive paths, and `--json` schema.
- [Phased Implementation Plan](docs/plan/PHASES.md) — 6 self-contained development phases with dependencies, fixtures, exit criteria, and starter prompts.

## Starting Phase 1

This repository is currently in the **planning** stage. To begin Phase 1 in a new conversation, copy the Phase 1 starter prompt from [`docs/plan/PHASES.md`](docs/plan/PHASES.md#phase-1-core-cli-parallel-walker-search-engine--texthtml).
