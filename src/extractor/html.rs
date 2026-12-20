use super::text::decode_text;
use super::{ExtractedUnit, Extractor, Location};

const HTML_RENDER_WIDTH: usize = 4096;

pub struct HtmlExtractor;

impl Extractor for HtmlExtractor {
    fn extract(&self, bytes: &[u8]) -> Result<Vec<ExtractedUnit>, String> {
        let decoded = decode_text(bytes);
        let text = html2text::from_read(decoded.as_bytes(), HTML_RENDER_WIDTH)
            .map_err(|e| format!("html2text error: {e}"))?;
        Ok(vec![ExtractedUnit {
            location: Location::Line,
            text,
        }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_text_from_html() {
        let html = br#"<!DOCTYPE html>
<html>
  <head>
    <title>Test Page</title>
    <style>body { color: red; }</style>
    <script>console.log("hidden_script_token");</script>
  </head>
  <body>
    <h1>Budget Report</h1>
    <p>Q3 forecast &amp; variance summary.</p>
  </body>
</html>"#;

        let units = HtmlExtractor.extract(html).unwrap();
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].location, Location::Line);
        assert!(units[0].text.contains("Budget Report"));
        assert!(units[0].text.contains("Q3 forecast & variance summary."));
        assert!(!units[0].text.contains("hidden_script_token"));
        assert!(!units[0].text.contains("color: red"));
    }
}
