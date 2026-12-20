use encoding_rs::{Encoding, WINDOWS_1252};

use super::{ExtractedUnit, Extractor, Location};

pub struct TextExtractor;

impl Extractor for TextExtractor {
    fn extract(&self, bytes: &[u8]) -> Result<Vec<ExtractedUnit>, String> {
        let text = decode_text(bytes);
        Ok(vec![ExtractedUnit {
            location: Location::Line,
            text,
        }])
    }
}

/// Decode raw text bytes into UTF-8, handling BOMs (UTF-8, UTF-16 LE/BE) and Windows-1252 fallback.
pub fn decode_text(bytes: &[u8]) -> String {
    if let Some((encoding, bom_len)) = Encoding::for_bom(bytes) {
        let (decoded, _) = encoding.decode_without_bom_handling(&bytes[bom_len..]);
        return decoded.into_owned();
    }

    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => {
            let (decoded, _) = WINDOWS_1252.decode_without_bom_handling(bytes);
            decoded.into_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_utf8_and_utf8_bom() {
        assert_eq!(decode_text(b"hello world"), "hello world");
        assert_eq!(decode_text(b"\xEF\xBB\xBFhello"), "hello");
    }

    #[test]
    fn decodes_utf16_le_bom() {
        let mut bytes = vec![0xFF, 0xFE];
        for unit in "Hello UTF-16".encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_text(&bytes), "Hello UTF-16");
    }

    #[test]
    fn decodes_utf16_be_bom() {
        let mut bytes = vec![0xFE, 0xFF];
        for unit in "Hello BE".encode_utf16() {
            bytes.extend_from_slice(&unit.to_be_bytes());
        }
        assert_eq!(decode_text(&bytes), "Hello BE");
    }

    #[test]
    fn decodes_windows_1252_fallback() {
        // 0x93 / 0x94 are smart quotes in Windows-1252, invalid standalone UTF-8.
        let bytes = b"caf\xe9";
        assert_eq!(decode_text(bytes), "café");
    }
}
