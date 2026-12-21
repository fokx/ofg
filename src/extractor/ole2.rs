use std::io::Cursor;
use std::panic::{catch_unwind, AssertUnwindSafe};

use office_oxide::doc::DocDocument;
use office_oxide::ppt::{PptDocument, TextType};
use office_oxide::xls::XlsDocument;
use office_oxide::{Document, DocumentFormat};

use super::{ExtractedUnit, Location};

/// Extract structured paragraphs (plus subdocuments) from a legacy binary `.doc`.
pub fn extract_doc(bytes: &[u8]) -> Result<Vec<ExtractedUnit>, String> {
    extract_legacy_with_guard(bytes, DocumentFormat::Doc)
}

/// Extract structured rows (plus comments and chart text) from a legacy binary `.xls`.
pub fn extract_xls(bytes: &[u8]) -> Result<Vec<ExtractedUnit>, String> {
    extract_legacy_with_guard(bytes, DocumentFormat::Xls)
}

/// Extract structured slides and speaker notes from a legacy binary `.ppt`.
pub fn extract_ppt(bytes: &[u8]) -> Result<Vec<ExtractedUnit>, String> {
    extract_legacy_with_guard(bytes, DocumentFormat::Ppt)
}

fn extract_legacy_with_guard(
    bytes: &[u8],
    format: DocumentFormat,
) -> Result<Vec<ExtractedUnit>, String> {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let doc = Document::from_reader(Cursor::new(bytes.to_vec()), format)
            .map_err(|e| e.to_string())?;
        extract_legacy_document(&doc)
    }));

    match result {
        Ok(res) => res,
        Err(_) => Err("internal parser panic while reading legacy Office file".to_owned()),
    }
}

/// Dispatch on the actual parsed document variant, because `office_oxide` may
/// auto-correct mismatched legacy extensions based on CFB stream names.
fn extract_legacy_document(doc: &Document) -> Result<Vec<ExtractedUnit>, String> {
    if let Some(d) = doc.as_doc() {
        Ok(extract_doc_inner(d))
    } else if let Some(x) = doc.as_xls() {
        Ok(extract_xls_inner(x))
    } else if let Some(p) = doc.as_ppt() {
        Ok(extract_ppt_inner(p))
    } else {
        Err("expected legacy OLE2 Office document".to_owned())
    }
}

fn extract_doc_inner(doc: &DocDocument) -> Vec<ExtractedUnit> {
    let mut units = Vec::new();
    let mut para_num: u32 = 0;

    for line in doc.plain_text_ref().lines() {
        let trimmed = line.trim_matches(|c| c == '\r' || c == '\n');
        if !trimmed.trim().is_empty() {
            para_num += 1;
            units.push(ExtractedUnit {
                location: Location::Paragraph(para_num),
                text: trimmed.to_owned(),
            });
        }
    }

    for sub in doc.subdocuments() {
        for line in sub.text.lines() {
            let trimmed = line.trim_matches(|c| c == '\r' || c == '\n');
            if !trimmed.trim().is_empty() {
                para_num += 1;
                units.push(ExtractedUnit {
                    location: Location::Paragraph(para_num),
                    text: trimmed.to_owned(),
                });
            }
        }
    }

    units
}

fn extract_xls_inner(xls: &XlsDocument) -> Vec<ExtractedUnit> {
    let mut units = Vec::new();

    for sheet in &xls.sheets {
        for (row_idx, row) in sheet.rows.iter().enumerate() {
            let mut values = Vec::new();
            for col_idx in 0..row.len() {
                if let Some(val) = sheet.display_text(row_idx, col_idx) {
                    let normalized = collapse_newlines(&val);
                    let trimmed = normalized.trim();
                    if !trimmed.is_empty() {
                        values.push(trimmed.to_owned());
                    }
                }
            }

            if !values.is_empty() {
                units.push(ExtractedUnit {
                    location: Location::SheetRow {
                        sheet: sheet.name.clone(),
                        row: (row_idx + 1) as u32,
                    },
                    text: values.join(" | "),
                });
            }
        }

        for comment in &sheet.comments {
            let normalized = collapse_newlines(&comment.text);
            let trimmed = normalized.trim();
            if !trimmed.is_empty() {
                units.push(ExtractedUnit {
                    location: Location::SheetRow {
                        sheet: sheet.name.clone(),
                        row: u32::from(comment.row) + 1,
                    },
                    text: trimmed.to_owned(),
                });
            }
        }

        for chart in &sheet.chart_text {
            let trimmed = chart.trim();
            if !trimmed.is_empty() {
                units.push(ExtractedUnit {
                    location: Location::SheetRow {
                        sheet: sheet.name.clone(),
                        row: 1,
                    },
                    text: trimmed.to_owned(),
                });
            }
        }
    }

    if !xls.chart_text().is_empty() {
        let fallback_sheet = xls
            .sheets
            .first()
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "Chart".to_owned());
        for chart in xls.chart_text() {
            let trimmed = chart.trim();
            if !trimmed.is_empty() {
                units.push(ExtractedUnit {
                    location: Location::SheetRow {
                        sheet: fallback_sheet.clone(),
                        row: 1,
                    },
                    text: trimmed.to_owned(),
                });
            }
        }
    }

    units
}

fn extract_ppt_inner(ppt: &PptDocument) -> Vec<ExtractedUnit> {
    let mut units = Vec::new();

    for (idx, slide) in ppt.slides.iter().enumerate() {
        let number = (idx + 1) as u32;
        let mut slide_parts = Vec::new();
        let mut notes_parts = Vec::new();

        for run in &slide.text_runs {
            let normalized = normalize_ppt_text(&run.text);
            let trimmed = normalized.trim_matches(|c| c == '\r' || c == '\n');
            if trimmed.trim().is_empty() {
                continue;
            }
            if run.text_type == TextType::Notes {
                notes_parts.push(trimmed.to_owned());
            } else {
                slide_parts.push(trimmed.to_owned());
            }
        }

        for table in &slide.tables {
            for row in &table.rows {
                let mut cells = Vec::new();
                for cell_runs in row {
                    let mut cell_parts = Vec::new();
                    for run in cell_runs {
                        let normalized = collapse_newlines(&normalize_ppt_text(&run.text));
                        let trimmed = normalized.trim();
                        if !trimmed.is_empty() {
                            cell_parts.push(trimmed.to_owned());
                        }
                    }
                    if !cell_parts.is_empty() {
                        cells.push(cell_parts.join(" "));
                    }
                }
                if !cells.is_empty() {
                    slide_parts.push(cells.join(" | "));
                }
            }
        }

        if !slide_parts.is_empty() {
            units.push(ExtractedUnit {
                location: Location::Slide {
                    number,
                    is_notes: false,
                },
                text: slide_parts.join("\n"),
            });
        }

        if !notes_parts.is_empty() {
            units.push(ExtractedUnit {
                location: Location::Slide {
                    number,
                    is_notes: true,
                },
                text: notes_parts.join("\n"),
            });
        }
    }

    if !ppt.master_text.is_empty() {
        let mut master_parts = Vec::new();
        for run in &ppt.master_text {
            let normalized = normalize_ppt_text(&run.text);
            let trimmed = normalized.trim_matches(|c| c == '\r' || c == '\n');
            if !trimmed.trim().is_empty() {
                master_parts.push(trimmed.to_owned());
            }
        }
        if !master_parts.is_empty() {
            units.push(ExtractedUnit {
                location: Location::Slide {
                    number: 1,
                    is_notes: false,
                },
                text: master_parts.join("\n"),
            });
        }
    }

    units
}

fn normalize_ppt_text(input: &str) -> String {
    input.replace(['\r', '\u{0B}'], "\n")
}

fn collapse_newlines(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_was_cr = false;
    for ch in input.chars() {
        match ch {
            '\r' => {
                out.push(' ');
                prev_was_cr = true;
            }
            '\n' => {
                if !prev_was_cr {
                    out.push(' ');
                }
                prev_was_cr = false;
            }
            _ => {
                out.push(ch);
                prev_was_cr = false;
            }
        }
    }
    out
}
