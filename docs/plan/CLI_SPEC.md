# `ofg` CLI Specification

## Invocation Syntax

```text
ofg [OPTIONS] <PATTERN> [PATH...]
```

- If `[PATH...]` is omitted, `ofg` searches the current working directory (`.`).
- If stdin is piped and no `[PATH...]` is given, `ofg` searches stdin as plain text.

## Exit Codes

| Code | Meaning |
| :--- | :--- |
| `0` | At least one match was found. |
| `1` | No matches were found (even if non-fatal file warnings occurred). |
| `2` | Fatal error (invalid CLI flags, invalid regex pattern, unreadable explicit target). |

## Flag Reference

### Pattern & Matching
| Flag | Description |
| :--- | :--- |
| `-i, --ignore-case` | Case-insensitive matching. |
| `-s, --case-sensitive` | Case-sensitive matching (overrides `-i` / `-S`). |
| `-S, --smart-case` | Case-insensitive if pattern is all lowercase, otherwise case-sensitive. |
| `-F, --fixed-strings` | Treat `<PATTERN>` as a literal string rather than a regex. |
| `-w, --word-regexp` | Match whole words only. |
| `-v, --invert-match` | Select non-matching lines/units. |

### Output Control
| Flag | Description |
| :--- | :--- |
| `-n, --line-number` | Show 1-based line numbers within text units (default on for TTY). |
| `-c, --count` | Print only the count of matching lines/units per file. |
| `-l, --files-with-matches` | Print only paths of files with matches. |
| `-C, --context <N>` | Print `N` lines before and after each match (within the same document unit). |
| `-A, --after-context <N>` | Print `N` lines after each match. |
| `-B, --before-context <N>` | Print `N` lines before each match. |
| `--color <WHEN>` | Colorize output: `auto` (default), `always`, `never`. |
| `--json` | Emit matches as newline-delimited JSON (NDJSON). |
| `--stats` | Print search statistics (files scanned, matches, elapsed time) to stderr. |
| `-q, --quiet` | Suppress all normal output; exit immediately with `0` on first match. |

### File Filtering & Traversal
| Flag | Description |
| :--- | :--- |
| `-g, --glob <GLOB>` | Include or exclude files/paths matching glob (prefix `!` to exclude). |
| `-t, --type <TYPE>` | Only search files of `<TYPE>` (e.g., `office`, `pdf`, `docx`, `xlsx`, `pptx`, `archive`, `html`, `txt`). |
| `-T, --type-not <TYPE>` | Exclude files of `<TYPE>`. |
| `--hidden` | Search hidden files and directories. |
| `--no-ignore` | Do not respect `.gitignore` / `.ignore` files. |
| `--max-depth <N>` | Maximum directory traversal depth. |
| `-j, --threads <N>` | Number of worker threads (defaults to logical CPU count). |

### Office & Archive Controls
| Flag | Description |
| :--- | :--- |
| `--no-archives` | Do not descend into `.zip`, `.7z`, or `.rar` archives. |
| `--max-archive-depth <N>` | Maximum nested archive recursion depth (default: `5`). |
| `--max-entry-size <BYTES>` | Maximum uncompressed size per archive entry, e.g. `100M` (default: `100M`). |
| `--max-archive-size <BYTES>` | Maximum total decompressed bytes per top-level archive (default: `500M`). |
| `--cache` / `--no-cache` | Enable or disable extraction cache (Phase 6; default enabled when cache dir is writable). |
| `--list-formats` | Print supported formats, extensions, and type aliases, then exit `0`. |
| `--verbose` | Print non-fatal warnings (encrypted, corrupt, or size-capped files) to stderr. |

## Output Examples

### Plain Text & HTML
```text
notes/readme.txt
12:See the Q3 budget forecast for details.

docs/index.html
45:Welcome to the Q3 budget forecast portal.
```

### Modern & Legacy MS Office (`.docx`, `.xlsx`, `.pptx`, `.doc`, `.xls`, `.ppt`)
```text
proposals/vendor_review.docx
[Paragraph 18] The total budget forecast for FY26 is $1.2M.

finance/2026_model.xlsx
[Sheet: Q1, Row 14] Revenue | Q1 | $420,000 | budget forecast

decks/all_hands.pptx
[Slide 3] Q1 Budget Forecast Overview
[Slide 3 Notes] Remind leadership that the budget forecast excludes capex.
```

### PDF
```text
reports/annual_report.pdf
[Page 7] Consolidated budget forecast and variance analysis.
```

### Nested Archives (`::` Virtual Path Separator)
```text
archives/2026_q1.zip::exports/decks.7z::all_hands.pptx
[Slide 3] Q1 Budget Forecast Overview
```

### `--json` NDJSON Schema (Phase 6)

Each line is a self-contained JSON object (`match`, `warning`, or `summary`):

```json
{"type":"match","path":"archives/2026_q1.zip::decks.7z::all_hands.pptx","format":"pptx","location":{"kind":"slide","number":3,"is_notes":false},"line_number":1,"text":"Q1 Budget Forecast Overview","submatches":[{"start":3,"end":18}]}
{"type":"warning","path":"locked/secret.docx","message":"password-protected or encrypted file skipped"}
{"type":"summary","files_scanned":42,"files_matched":3,"matches":5,"elapsed_ms":18}
```
