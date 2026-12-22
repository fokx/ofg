use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use serde::{Deserialize, Serialize};

use crate::detect::FileFormat;
use crate::extractor::ExtractedUnit;

const CACHE_SCHEMA_VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "-v1");

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Serialize, Deserialize)]
struct CachedExtraction {
    version: String,
    units: Vec<ExtractedUnit>,
}

/// Content-addressed extraction cache keyed on `(CACHE_SCHEMA_VERSION, format, blake3(bytes))`.
#[derive(Debug)]
pub struct ExtractionCache {
    dir: PathBuf,
    hits: AtomicUsize,
    misses: AtomicUsize,
}

impl ExtractionCache {
    /// Returns true for structured/parsed formats whose extraction is worth caching.
    pub fn is_cacheable(format: FileFormat) -> bool {
        matches!(
            format,
            FileFormat::Html
                | FileFormat::Docx
                | FileFormat::Xlsx
                | FileFormat::Pptx
                | FileFormat::Doc
                | FileFormat::Xls
                | FileFormat::Ppt
                | FileFormat::Pdf
        )
    }

    /// Resolve the default cache directory (`OFG_CACHE_DIR` if non-empty, else OS cache dir + `/ofg`),
    /// ensure it exists and is writable. Returns `None` if unavailable or unwritable.
    pub fn open_default() -> Option<Self> {
        let dir = match env::var_os("OFG_CACHE_DIR") {
            Some(val) if !val.is_empty() => PathBuf::from(val),
            _ => dirs::cache_dir()?.join("ofg"),
        };
        Self::open_dir(dir)
    }

    /// Open a cache rooted at `dir`, verifying that it can be created and written to.
    pub fn open_dir(dir: PathBuf) -> Option<Self> {
        fs::create_dir_all(&dir).ok()?;
        let probe_name = format!(
            ".probe-{}-{}",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let probe_path = dir.join(probe_name);
        fs::write(&probe_path, b"").ok()?;
        let _ = fs::remove_file(&probe_path);

        Some(Self {
            dir,
            hits: AtomicUsize::new(0),
            misses: AtomicUsize::new(0),
        })
    }

    /// Compute the hex BLAKE3 cache key for `(CACHE_SCHEMA_VERSION, format, bytes)`.
    pub fn cache_key(format: FileFormat, bytes: &[u8]) -> String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(CACHE_SCHEMA_VERSION.as_bytes());
        hasher.update(b"\0");
        hasher.update(format.as_str().as_bytes());
        hasher.update(b"\0");
        hasher.update(bytes);
        hasher.finalize().to_hex().to_string()
    }

    fn entry_path(&self, key: &str) -> (PathBuf, PathBuf) {
        let shard = &key[..2];
        let shard_dir = self.dir.join(shard);
        let file_path = shard_dir.join(format!("{key}.json"));
        (shard_dir, file_path)
    }

    pub fn get(&self, format: FileFormat, bytes: &[u8]) -> Option<Vec<ExtractedUnit>> {
        let key = Self::cache_key(format, bytes);
        let (_, path) = self.entry_path(&key);
        let data = match fs::read(&path) {
            Ok(d) => d,
            Err(_) => {
                self.misses.fetch_add(1, Ordering::Relaxed);
                return None;
            }
        };

        let entry: CachedExtraction = match serde_json::from_slice(&data) {
            Ok(e) => e,
            Err(_) => {
                self.misses.fetch_add(1, Ordering::Relaxed);
                return None;
            }
        };

        if entry.version != CACHE_SCHEMA_VERSION {
            self.misses.fetch_add(1, Ordering::Relaxed);
            return None;
        }

        self.hits.fetch_add(1, Ordering::Relaxed);
        Some(entry.units)
    }

    pub fn put(&self, format: FileFormat, bytes: &[u8], units: &[ExtractedUnit]) {
        let key = Self::cache_key(format, bytes);
        let (shard_dir, final_path) = self.entry_path(&key);
        if fs::create_dir_all(&shard_dir).is_err() {
            return;
        }

        let payload = CachedExtraction {
            version: CACHE_SCHEMA_VERSION.to_owned(),
            units: units.to_vec(),
        };
        let Ok(encoded) = serde_json::to_vec(&payload) else {
            return;
        };

        let tmp_name = format!(
            "{key}.{}.{}.tmp",
            std::process::id(),
            TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let tmp_path = shard_dir.join(tmp_name);
        if fs::write(&tmp_path, &encoded).is_ok() {
            if fs::rename(&tmp_path, &final_path).is_err() {
                let _ = fs::remove_file(&tmp_path);
            }
        } else {
            let _ = fs::remove_file(&tmp_path);
        }
    }

    pub fn hits(&self) -> usize {
        self.hits.load(Ordering::Relaxed)
    }

    pub fn misses(&self) -> usize {
        self.misses.load(Ordering::Relaxed)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extractor::Location;
    use tempfile::TempDir;

    #[test]
    fn miss_put_hit_roundtrip() {
        let tmp = TempDir::new().unwrap();
        let cache = ExtractionCache::open_dir(tmp.path().to_path_buf()).unwrap();
        let content = b"fake docx bytes";
        let units = vec![
            ExtractedUnit {
                location: Location::Paragraph(1),
                text: "Hello world".to_owned(),
            },
            ExtractedUnit {
                location: Location::Slide {
                    number: 2,
                    is_notes: true,
                },
                text: "Speaker note".to_owned(),
            },
        ];

        assert!(cache.get(FileFormat::Docx, content).is_none());
        assert_eq!(cache.misses(), 1);
        assert_eq!(cache.hits(), 0);

        cache.put(FileFormat::Docx, content, &units);

        let loaded = cache.get(FileFormat::Docx, content).unwrap();
        assert_eq!(loaded, units);
        assert_eq!(cache.hits(), 1);
        assert_eq!(cache.misses(), 1);
    }

    #[test]
    fn different_bytes_and_different_format_invalidate_key() {
        let tmp = TempDir::new().unwrap();
        let cache = ExtractionCache::open_dir(tmp.path().to_path_buf()).unwrap();
        let units = vec![ExtractedUnit {
            location: Location::Page(1),
            text: "Original".to_owned(),
        }];

        cache.put(FileFormat::Pdf, b"content-v1", &units);

        // Modified content must miss.
        assert!(cache.get(FileFormat::Pdf, b"content-v2").is_none());
        // Same content with different format must miss.
        assert!(cache.get(FileFormat::Html, b"content-v1").is_none());
        // Key values differ.
        assert_ne!(
            ExtractionCache::cache_key(FileFormat::Pdf, b"content-v1"),
            ExtractionCache::cache_key(FileFormat::Pdf, b"content-v2")
        );
        assert_ne!(
            ExtractionCache::cache_key(FileFormat::Pdf, b"content-v1"),
            ExtractionCache::cache_key(FileFormat::Html, b"content-v1")
        );
    }

    #[test]
    fn corrupt_cache_file_is_treated_as_miss() {
        let tmp = TempDir::new().unwrap();
        let cache = ExtractionCache::open_dir(tmp.path().to_path_buf()).unwrap();
        let bytes = b"corrupt test";
        let key = ExtractionCache::cache_key(FileFormat::Html, bytes);
        let (shard_dir, path) = cache.entry_path(&key);
        fs::create_dir_all(&shard_dir).unwrap();
        fs::write(&path, b"{not valid json").unwrap();

        assert!(cache.get(FileFormat::Html, bytes).is_none());
        assert_eq!(cache.misses(), 1);
        assert_eq!(cache.hits(), 0);
    }
}
