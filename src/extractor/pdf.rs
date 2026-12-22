use std::panic::{catch_unwind, AssertUnwindSafe};

use pdf_oxide::document::PdfDocument;
use pdf_oxide::error::Error as PdfError;

use super::{ExtractedUnit, Location};

const ENCRYPTED_MSG: &str = "password-protected or encrypted PDF skipped";

/// Extract text page-by-page from a PDF byte buffer into `Location::Page(n)` units.
pub fn extract_pdf(bytes: &[u8]) -> Result<Vec<ExtractedUnit>, String> {
    let result = catch_unwind(AssertUnwindSafe(|| extract_pdf_inner(bytes)));
    match result {
        Ok(res) => res,
        Err(_) => Err("internal parser panic while reading PDF file".to_owned()),
    }
}

fn extract_pdf_inner(bytes: &[u8]) -> Result<Vec<ExtractedUnit>, String> {
    let doc = PdfDocument::from_bytes(bytes.to_vec()).map_err(map_pdf_error)?;

    if doc.is_encrypted() && !doc.is_authenticated() {
        match doc.authenticate(b"") {
            Ok(true) if doc.is_authenticated() => {}
            _ => return Err(ENCRYPTED_MSG.to_owned()),
        }
    }

    let page_count = doc.page_count().map_err(map_pdf_error)?;
    let mut units = Vec::new();
    let mut first_err: Option<String> = None;

    for page_idx in 0..page_count {
        match doc.extract_text(page_idx) {
            Ok(text) => {
                let normalized = normalize_line_endings(&text);
                if !normalized.trim().is_empty() {
                    units.push(ExtractedUnit {
                        location: Location::Page((page_idx + 1) as u32),
                        text: normalized,
                    });
                }
            }
            Err(PdfError::EncryptedPdf) => {
                return Err(ENCRYPTED_MSG.to_owned());
            }
            Err(err) => {
                if first_err.is_none() {
                    first_err = Some(err.to_string());
                }
            }
        }
    }

    if units.is_empty() {
        if let Some(err) = first_err {
            return Err(err);
        }
    }

    Ok(units)
}

fn map_pdf_error(err: PdfError) -> String {
    match err {
        PdfError::EncryptedPdf => ENCRYPTED_MSG.to_owned(),
        other => other.to_string(),
    }
}

fn normalize_line_endings(input: &str) -> String {
    input.replace("\r\n", "\n").replace('\r', "\n")
}
