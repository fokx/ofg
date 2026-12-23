# `ofg` — office-grep

**`ofg`** (`office-grep`) is a fast, self-contained, single-binary Rust CLI tool for searching text inside Microsoft Office documents (`.doc`, `.docx`, `.xls`, `.xlsx`, `.ppt`, `.pptx`), PDFs (`.pdf`), HTML (`.html`, `.htm`, `.xhtml`), plain text files, and nested archives (`.zip`, `.7z`, `.rar`).

Inspired by `ripgrep` (`rg`) and `ripgrep-all` (`rga`), `ofg` requires **zero external runtime tools** (`pandoc`, `pdftotext`, `libreoffice`, `unrar`, `7z`) and builds with pure-Rust crates for easy static compilation and zero-setup distribution.

## Supported Formats

| Category | Extensions | Pure-Rust Engine |
| :--- | :--- | :--- |
| Plain Text | `.txt`, `.md`, `.csv`, `.log`, etc. | `grep-searcher` + `encoding_rs` |
| HTML | `.html`, `.htm`, `.xhtml` | `html2text` |
| Modern MS Office (OOXML) | `.docx`, `.xlsx`, `.pptx` | `office_oxide` |
| Legacy MS Office (OLE2/CFB) | `.doc`, `.xls`, `.ppt` | `office_oxide` |
| PDF | `.pdf` | `pdf_oxide` |
| Archives (Recursive) | `.zip`, `.7z`, `.rar` | `zip`, `sevenz-rust2`, `unarc-rs` |

## Installation

Install from crates.io:

```sh
cargo install ofg
```

Or build from source:

```sh
cargo build --release
```

## Usage

```sh
# Search the current directory recursively (respects .gitignore)
ofg "quarterly report"

# Search specific files or directories
ofg "budget" docs/ report.docx

# Case-insensitive, smart-case, fixed-string, and whole-word matching
ofg -i "invoice"
ofg -S "Error"
ofg -F "foo.bar()"
ofg -w "total"

# Filter by file type (use --list-formats to see all types and aliases)
ofg -t office "confidential"
ofg -t pdf "contract"
ofg --list-formats

# Emit newline-delimited JSON (NDJSON)
ofg --json "needle" docs/

# Control archive descent and extraction cache
ofg --no-archives "needle"
ofg --no-cache "needle"

# Generate shell completions (bash, elvish, fish, powershell, zsh)
ofg --completions bash
```

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
# ofg
