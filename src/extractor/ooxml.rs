use std::io::Cursor;

use office_oxide::docx::{
    BlockElement, ParagraphContent, Run, RunContent, StyleSheet as DocxStyleSheet,
};
use office_oxide::pptx::{GraphicContent, Shape, ShapePosition, Table as PptxTable, TextBody, TextContent};
use office_oxide::xlsx::CellRef;
use office_oxide::{Document, DocumentFormat};

use super::{ExtractedUnit, Location};

/// Extract structured paragraphs (and table rows, headers, footers, notes, comments) from a `.docx`.
pub fn extract_docx(bytes: &[u8]) -> Result<Vec<ExtractedUnit>, String> {
    let doc = Document::from_reader(Cursor::new(bytes.to_vec()), DocumentFormat::Docx)
        .map_err(|e| e.to_string())?;
    let docx = doc
        .as_docx()
        .ok_or_else(|| "expected DOCX document".to_owned())?;
    let styles = docx.styles.as_ref();

    let mut units = Vec::new();
    let mut para_num: u32 = 0;

    // Body elements first so [Paragraph N] numbers match the main document flow.
    extract_docx_blocks(&docx.body.elements, styles, &mut para_num, &mut units);

    // Active headers and footers.
    for hf in docx
        .headers_footers
        .iter()
        .filter(|hf| hf.active && hf.is_header)
    {
        extract_docx_blocks(&hf.content, styles, &mut para_num, &mut units);
    }
    for hf in docx
        .headers_footers
        .iter()
        .filter(|hf| hf.active && !hf.is_header)
    {
        extract_docx_blocks(&hf.content, styles, &mut para_num, &mut units);
    }

    // Footnotes and endnotes.
    for note in docx.footnotes.iter().chain(docx.endnotes.iter()) {
        extract_docx_blocks(&note.content, styles, &mut para_num, &mut units);
    }

    // Comments.
    for comment in &docx.comments {
        extract_docx_blocks(&comment.content, styles, &mut para_num, &mut units);
    }

    Ok(units)
}

fn extract_docx_blocks(
    blocks: &[BlockElement],
    styles: Option<&DocxStyleSheet>,
    para_num: &mut u32,
    units: &mut Vec<ExtractedUnit>,
) {
    for block in blocks {
        match block {
            BlockElement::Paragraph(p) => {
                let para_style = p.properties.as_ref().and_then(|pp| pp.style_id.as_deref());
                let mut text = String::new();
                for content in &p.content {
                    match content {
                        ParagraphContent::Run(run) => {
                            append_docx_run(run, para_style, styles, &mut text);
                        }
                        ParagraphContent::Hyperlink(hl) => {
                            for run in &hl.runs {
                                append_docx_run(run, para_style, styles, &mut text);
                            }
                        }
                    }
                }
                let trimmed = text.trim_matches(|c| c == '\r' || c == '\n');
                if !trimmed.trim().is_empty() {
                    *para_num += 1;
                    units.push(ExtractedUnit {
                        location: Location::Paragraph(*para_num),
                        text: trimmed.to_owned(),
                    });
                }
            }
            BlockElement::Table(table) => {
                for row in &table.rows {
                    let mut cells = Vec::new();
                    for cell in &row.cells {
                        if cell.properties.as_ref().is_some_and(|p| p.deleted) {
                            continue;
                        }
                        let cell_text = flatten_docx_blocks(&cell.content, styles);
                        let cell_text = collapse_newlines(&cell_text);
                        if !cell_text.trim().is_empty() {
                            cells.push(cell_text.trim().to_owned());
                        }
                    }
                    if !cells.is_empty() {
                        *para_num += 1;
                        units.push(ExtractedUnit {
                            location: Location::Paragraph(*para_num),
                            text: cells.join(" | "),
                        });
                    }
                }
            }
        }
    }
}

fn flatten_docx_blocks(blocks: &[BlockElement], styles: Option<&DocxStyleSheet>) -> String {
    let mut parts = Vec::new();
    for block in blocks {
        match block {
            BlockElement::Paragraph(p) => {
                let para_style = p.properties.as_ref().and_then(|pp| pp.style_id.as_deref());
                let mut text = String::new();
                for content in &p.content {
                    match content {
                        ParagraphContent::Run(run) => {
                            append_docx_run(run, para_style, styles, &mut text);
                        }
                        ParagraphContent::Hyperlink(hl) => {
                            for run in &hl.runs {
                                append_docx_run(run, para_style, styles, &mut text);
                            }
                        }
                    }
                }
                let trimmed = text.trim_matches(|c| c == '\r' || c == '\n');
                if !trimmed.trim().is_empty() {
                    parts.push(trimmed.to_owned());
                }
            }
            BlockElement::Table(table) => {
                for row in &table.rows {
                    let mut cells = Vec::new();
                    for cell in &row.cells {
                        if cell.properties.as_ref().is_some_and(|p| p.deleted) {
                            continue;
                        }
                        let cell_text = flatten_docx_blocks(&cell.content, styles);
                        let cell_text = collapse_newlines(&cell_text);
                        if !cell_text.trim().is_empty() {
                            cells.push(cell_text.trim().to_owned());
                        }
                    }
                    if !cells.is_empty() {
                        parts.push(cells.join(" | "));
                    }
                }
            }
        }
    }
    parts.join("\n")
}

fn append_docx_run(
    run: &Run,
    para_style: Option<&str>,
    styles: Option<&DocxStyleSheet>,
    out: &mut String,
) {
    let is_hidden = match styles {
        Some(sheet) => sheet.effective_hidden(para_style, run.properties.as_ref()),
        None => run
            .properties
            .as_ref()
            .and_then(|rp| rp.hidden)
            .unwrap_or(false),
    };
    if is_hidden {
        return;
    }

    for content in &run.content {
        match content {
            RunContent::Text(t) => out.push_str(t),
            RunContent::Tab => out.push('\t'),
            RunContent::Break(_) => out.push('\n'),
            RunContent::FormField(ff) => {
                if let Some(display) = &ff.display_text {
                    out.push_str(display);
                }
            }
            RunContent::Drawing(d) => {
                for line in d.chart_text.iter().chain(d.dgm_text.iter()) {
                    if !line.trim().is_empty() {
                        if !out.is_empty() && !out.ends_with('\n') {
                            out.push('\n');
                        }
                        out.push_str(line);
                    }
                }
            }
            RunContent::TextBox(inner_blocks) => {
                let inner = flatten_docx_blocks(inner_blocks, styles);
                if !inner.trim().is_empty() {
                    if !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                    out.push_str(&inner);
                }
            }
            RunContent::FootnoteRef(..)
            | RunContent::EndnoteRef(..)
            | RunContent::CommentRef(_)
            | RunContent::CommentRangeStart(_)
            | RunContent::DeferredPart(_) => {}
        }
    }
}

/// Extract structured rows (plus comments, text shapes, and chart text) across all worksheets of an `.xlsx`.
pub fn extract_xlsx(bytes: &[u8]) -> Result<Vec<ExtractedUnit>, String> {
    let doc = Document::from_reader(Cursor::new(bytes.to_vec()), DocumentFormat::Xlsx)
        .map_err(|e| e.to_string())?;
    let xlsx = doc
        .as_xlsx()
        .ok_or_else(|| "expected XLSX document".to_owned())?;

    let date_indices = xlsx.date_style_indices();
    let mut units = Vec::new();
    let mut cell_buf = String::new();

    for ws in &xlsx.worksheets {
        for (pos, row) in ws.rows.iter().enumerate() {
            let row_num = if row.index > 0 {
                row.index
            } else {
                (pos + 1) as u32
            };

            let mut values = Vec::new();
            for cell in &row.cells {
                cell_buf.clear();
                xlsx.write_cell_value_fast(cell, &mut cell_buf, &date_indices);
                let normalized = collapse_newlines(&cell_buf);
                let trimmed = normalized.trim();
                if !trimmed.is_empty() {
                    values.push(trimmed.to_owned());
                }
            }

            if !values.is_empty() {
                units.push(ExtractedUnit {
                    location: Location::SheetRow {
                        sheet: ws.name.clone(),
                        row: row_num,
                    },
                    text: values.join(" | "),
                });
            }
        }

        for comment in ws.comments.iter() {
            let text = collapse_newlines(&comment.text);
            if !text.trim().is_empty() {
                let row_num = CellRef::parse(&comment.cell_ref).map_or(1, |r| r.row + 1);
                units.push(ExtractedUnit {
                    location: Location::SheetRow {
                        sheet: ws.name.clone(),
                        row: row_num,
                    },
                    text: text.trim().to_owned(),
                });
            }
        }

        for shape in ws.text_shapes.iter() {
            let text = shape.text.trim();
            if !text.is_empty() {
                units.push(ExtractedUnit {
                    location: Location::SheetRow {
                        sheet: ws.name.clone(),
                        row: 1,
                    },
                    text: text.to_owned(),
                });
            }
        }

        for chart in &ws.chart_text {
            let text = chart.trim();
            if !text.is_empty() {
                units.push(ExtractedUnit {
                    location: Location::SheetRow {
                        sheet: ws.name.clone(),
                        row: 1,
                    },
                    text: text.to_owned(),
                });
            }
        }
    }

    if !xlsx.chart_text.is_empty() {
        let fallback_sheet = xlsx
            .worksheets
            .first()
            .map(|ws| ws.name.clone())
            .unwrap_or_else(|| "Chart".to_owned());
        for chart in &xlsx.chart_text {
            let text = chart.trim();
            if !text.is_empty() {
                units.push(ExtractedUnit {
                    location: Location::SheetRow {
                        sheet: fallback_sheet.clone(),
                        row: 1,
                    },
                    text: text.to_owned(),
                });
            }
        }
    }

    Ok(units)
}

/// Extract structured slides and separate speaker notes units from a `.pptx`.
pub fn extract_pptx(bytes: &[u8]) -> Result<Vec<ExtractedUnit>, String> {
    let doc = Document::from_reader(Cursor::new(bytes.to_vec()), DocumentFormat::Pptx)
        .map_err(|e| e.to_string())?;
    let pptx = doc
        .as_pptx()
        .ok_or_else(|| "expected PPTX document".to_owned())?;

    let mut units = Vec::new();

    for (idx, slide) in pptx.slides.iter().enumerate() {
        if slide.parse_error.is_some() {
            continue;
        }
        let number = (idx + 1) as u32;

        let mut entries = Vec::new();
        collect_pptx_text_entries(&slide.shapes, &mut entries);
        entries.sort_by(|a, b| spatial_cmp(&a.0, &b.0));

        let mut slide_parts = Vec::new();
        for (_, text) in entries {
            if !text.trim().is_empty() {
                slide_parts.push(text);
            }
        }
        for comment in slide.comments() {
            let text = comment.text.trim();
            if !text.is_empty() {
                slide_parts.push(text.to_owned());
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

        if let Some(ref notes_body) = slide.notes {
            let notes_text = render_pptx_text_body(notes_body);
            if !notes_text.trim().is_empty() {
                units.push(ExtractedUnit {
                    location: Location::Slide {
                        number,
                        is_notes: true,
                    },
                    text: notes_text,
                });
            }
        }
    }

    Ok(units)
}

fn collect_pptx_text_entries(
    shapes: &[Shape],
    entries: &mut Vec<(Option<ShapePosition>, String)>,
) {
    for shape in shapes {
        match shape {
            Shape::AutoShape(auto) => {
                if let Some(ref tb) = auto.text_body {
                    let text = render_pptx_text_body(tb);
                    if !text.trim().is_empty() {
                        entries.push((auto.position.clone(), text));
                    }
                }
            }
            Shape::Group(grp) => {
                collect_pptx_text_entries(&grp.children, entries);
            }
            Shape::GraphicFrame(gf) => match &gf.content {
                GraphicContent::Table(tbl) => {
                    let text = render_pptx_table(tbl);
                    if !text.trim().is_empty() {
                        entries.push((gf.position.clone(), text));
                    }
                }
                GraphicContent::Text(lines) => {
                    let text = lines.join("\n");
                    if !text.trim().is_empty() {
                        entries.push((gf.position.clone(), text));
                    }
                }
                GraphicContent::OleObject(_) | GraphicContent::Unknown => {}
            },
            Shape::Picture(_) | Shape::Connector(_) => {}
        }
    }
}

fn render_pptx_text_body(body: &TextBody) -> String {
    let mut parts = Vec::new();
    for para in &body.paragraphs {
        let mut line = String::new();
        for content in &para.content {
            match content {
                TextContent::Run(run) => line.push_str(&run.text),
                TextContent::LineBreak => line.push('\n'),
                TextContent::Field(field) => line.push_str(&field.text),
            }
        }
        let trimmed = line.trim_matches(|c| c == '\r' || c == '\n');
        if !trimmed.trim().is_empty() {
            parts.push(trimmed.to_owned());
        }
    }
    parts.join("\n")
}

fn render_pptx_table(table: &PptxTable) -> String {
    let mut rows = Vec::new();
    for row in &table.rows {
        let mut cells = Vec::new();
        for cell in &row.cells {
            if cell.h_merge || cell.v_merge {
                continue;
            }
            if let Some(ref tb) = cell.text_body {
                let text = collapse_newlines(&render_pptx_text_body(tb));
                if !text.trim().is_empty() {
                    cells.push(text.trim().to_owned());
                }
            }
        }
        if !cells.is_empty() {
            rows.push(cells.join(" | "));
        }
    }
    rows.join("\n")
}

fn spatial_cmp(a: &Option<ShapePosition>, b: &Option<ShapePosition>) -> std::cmp::Ordering {
    match (a, b) {
        (Some(a), Some(b)) => a.y.cmp(&b.y).then(a.x.cmp(&b.x)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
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
