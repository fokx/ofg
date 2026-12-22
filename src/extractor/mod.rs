pub mod html;
pub mod ole2;
pub mod ooxml;
pub mod pdf;
pub mod text;

use crate::detect::FileFormat;
use serde::{Deserialize, Serialize};

/// Logical location inside an extracted document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Location {
    Line,
    Page(u32),
    Slide { number: u32, is_notes: bool },
    SheetRow { sheet: String, row: u32 },
    Paragraph(u32),
}

/// A logical unit of UTF-8 text extracted from a document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractedUnit {
    pub location: Location,
    pub text: String,
}

/// Trait implemented by format-specific extractors.
pub trait Extractor: Send + Sync {
    fn extract(&self, bytes: &[u8]) -> Result<Vec<ExtractedUnit>, String>;
}

/// Dispatch extraction based on detected format.
pub fn extract(format: FileFormat, bytes: &[u8]) -> Result<Vec<ExtractedUnit>, String> {
    match format {
        FileFormat::PlainText => text::TextExtractor.extract(bytes),
        FileFormat::Html => html::HtmlExtractor.extract(bytes),
        FileFormat::Docx => ooxml::extract_docx(bytes),
        FileFormat::Xlsx => ooxml::extract_xlsx(bytes),
        FileFormat::Pptx => ooxml::extract_pptx(bytes),
        FileFormat::Doc => ole2::extract_doc(bytes),
        FileFormat::Xls => ole2::extract_xls(bytes),
        FileFormat::Ppt => ole2::extract_ppt(bytes),
        FileFormat::Pdf => pdf::extract_pdf(bytes),
        FileFormat::Zip | FileFormat::SevenZ | FileFormat::Rar | FileFormat::Binary => {
            Ok(Vec::new())
        }
    }
}
