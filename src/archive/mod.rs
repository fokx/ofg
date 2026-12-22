pub mod rar;
pub mod sevenz;
pub mod zip;

use std::io::{self, Read, Seek};

use crate::detect::FileFormat;
use crate::error::FileWarning;

/// Safety limits enforced while descending into archives.
#[derive(Debug, Clone, Copy)]
pub struct ArchiveLimits {
    pub max_depth: usize,
    pub max_entry_size: u64,
    pub max_archive_size: u64,
}

/// Shared byte budget for a single top-level archive and all nested archives inside it.
#[derive(Debug, Clone)]
pub struct ArchiveBudget {
    pub total_bytes_read: u64,
    pub limit: u64,
}

impl ArchiveBudget {
    pub fn new(limit: u64) -> Self {
        Self {
            total_bytes_read: 0,
            limit,
        }
    }

    pub fn remaining(&self) -> u64 {
        self.limit.saturating_sub(self.total_bytes_read)
    }

    pub fn is_exhausted(&self) -> bool {
        self.total_bytes_read >= self.limit
    }

    pub fn charge(&mut self, bytes: u64) {
        self.total_bytes_read = self.total_bytes_read.saturating_add(bytes);
    }
}

/// Result of reading a single archive entry under entry and archive byte caps.
#[derive(Debug, PartialEq, Eq)]
pub enum BoundedRead {
    Ok(Vec<u8>),
    EntryLimitExceeded,
    ArchiveLimitExceeded,
}

/// Normalize archive entry paths to forward slashes with leading `/` or `./` stripped.
pub fn normalize_entry_name(name: &str) -> String {
    let mut s = name.replace('\\', "/");
    while let Some(rest) = s.strip_prefix('/') {
        s = rest.to_owned();
    }
    while let Some(rest) = s.strip_prefix("./") {
        s = rest.to_owned();
    }
    s
}

/// Format a virtual path joining a parent archive path and an entry name with `::`.
pub fn join_virtual_path(parent: &str, entry_name: &str) -> String {
    let normalized = normalize_entry_name(entry_name);
    format!("{parent}::{normalized}")
}

/// Read an archive entry stream while enforcing both `max_entry_size` and the remaining
/// cumulative `budget`. Uses `Read::take(effective_cap + 1)` so forged header sizes cannot
/// bypass limits or cause unbounded allocation.
pub fn read_bounded<R: Read>(
    reader: R,
    max_entry_size: u64,
    budget: &mut ArchiveBudget,
) -> io::Result<BoundedRead> {
    let remaining = budget.remaining();
    if remaining == 0 {
        return Ok(BoundedRead::ArchiveLimitExceeded);
    }

    let archive_is_tighter = remaining < max_entry_size;
    let effective_cap = max_entry_size.min(remaining);
    let read_limit = effective_cap.saturating_add(1);

    let mut limited = reader.take(read_limit);
    let mut out = Vec::new();
    let mut chunk = [0u8; 8192];

    loop {
        let n = limited.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        budget.charge(n as u64);
        if (out.len() as u64).saturating_add(n as u64) > effective_cap {
            return if archive_is_tighter {
                Ok(BoundedRead::ArchiveLimitExceeded)
            } else {
                Ok(BoundedRead::EntryLimitExceeded)
            };
        }
        out.extend_from_slice(&chunk[..n]);
    }

    Ok(BoundedRead::Ok(out))
}

/// Dispatch archive iteration based on `format`.
#[allow(clippy::too_many_arguments)]
pub fn visit_archive<R, F, W, S>(
    format: FileFormat,
    reader: R,
    archive_vpath: &str,
    limits: ArchiveLimits,
    budget: &mut ArchiveBudget,
    on_entry: &mut F,
    on_warning: &mut W,
    should_stop: &S,
) where
    R: Read + Seek,
    F: FnMut(&str, &str, Vec<u8>, &mut ArchiveBudget),
    W: FnMut(FileWarning),
    S: Fn() -> bool,
{
    match format {
        FileFormat::Zip => zip::visit_zip(
            reader,
            archive_vpath,
            limits,
            budget,
            on_entry,
            on_warning,
            should_stop,
        ),
        FileFormat::SevenZ => sevenz::visit_sevenz(
            reader,
            archive_vpath,
            limits,
            budget,
            on_entry,
            on_warning,
            should_stop,
        ),
        FileFormat::Rar => rar::visit_rar(
            reader,
            archive_vpath,
            limits,
            budget,
            on_entry,
            on_warning,
            should_stop,
        ),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn normalizes_and_joins_virtual_paths() {
        assert_eq!(normalize_entry_name(r"\foo\bar.txt"), "foo/bar.txt");
        assert_eq!(normalize_entry_name("./dir/file.docx"), "dir/file.docx");
        assert_eq!(
            join_virtual_path("outer.zip", "./exports\\deck.pptx"),
            "outer.zip::exports/deck.pptx"
        );
    }

    #[test]
    fn read_bounded_enforces_entry_and_archive_limits() {
        let data = vec![b'a'; 100];
        let mut budget = ArchiveBudget::new(200);
        assert_eq!(
            read_bounded(Cursor::new(&data), 100, &mut budget).unwrap(),
            BoundedRead::Ok(data.clone())
        );
        assert_eq!(budget.total_bytes_read, 100);

        // Entry limit hit before archive limit.
        let mut budget2 = ArchiveBudget::new(200);
        assert_eq!(
            read_bounded(Cursor::new(&data), 50, &mut budget2).unwrap(),
            BoundedRead::EntryLimitExceeded
        );

        // Archive budget hit before entry limit.
        let mut budget3 = ArchiveBudget::new(50);
        assert_eq!(
            read_bounded(Cursor::new(&data), 100, &mut budget3).unwrap(),
            BoundedRead::ArchiveLimitExceeded
        );
    }
}
