use std::io::{Read, Seek};

use sevenz_rust2::{ArchiveReader, EntryDecision, Error as SevenZError, Password};

use crate::archive::{join_virtual_path, read_bounded, ArchiveBudget, ArchiveLimits, BoundedRead};
use crate::error::FileWarning;

#[allow(clippy::too_many_arguments)]
pub fn visit_sevenz<R, F, W, S>(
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
    let mut archive = match ArchiveReader::new(reader, Password::empty()) {
        Ok(a) => a,
        Err(err) => {
            let message = match err {
                SevenZError::PasswordRequired | SevenZError::MaybeBadPassword(_) => {
                    "password-protected or encrypted 7z archive skipped".to_owned()
                }
                other => format!("failed to open 7z archive: {other}"),
            };
            on_warning(FileWarning {
                path: archive_vpath.to_owned(),
                message,
            });
            return;
        }
    };

    let res = archive.for_each_entries_with_decision(|entry, entry_reader| {
        if should_stop() {
            return Ok(EntryDecision::Stop);
        }
        if budget.is_exhausted() {
            on_warning(FileWarning {
                path: archive_vpath.to_owned(),
                message: format!("archive size limit reached ({} bytes)", limits.max_archive_size),
            });
            return Ok(EntryDecision::Stop);
        }
        if entry.is_directory() {
            return Ok(EntryDecision::Continue);
        }

        let entry_name = entry.name().to_owned();
        let entry_vpath = join_virtual_path(archive_vpath, &entry_name);

        if entry.size() > limits.max_entry_size {
            on_warning(FileWarning {
                path: entry_vpath,
                message: format!(
                    "entry skipped: uncompressed size {} exceeds limit ({} bytes)",
                    entry.size(),
                    limits.max_entry_size
                ),
            });
            return Ok(EntryDecision::SkipBlock);
        }

        match read_bounded(entry_reader, limits.max_entry_size, budget) {
            Ok(BoundedRead::Ok(bytes)) => {
                on_entry(&entry_name, &entry_vpath, bytes, budget);
                Ok(EntryDecision::Continue)
            }
            Ok(BoundedRead::EntryLimitExceeded) => {
                on_warning(FileWarning {
                    path: entry_vpath,
                    message: format!(
                        "entry skipped: decompressed size exceeds limit ({} bytes)",
                        limits.max_entry_size
                    ),
                });
                Ok(EntryDecision::SkipBlock)
            }
            Ok(BoundedRead::ArchiveLimitExceeded) => {
                on_warning(FileWarning {
                    path: entry_vpath,
                    message: format!(
                        "archive size limit reached ({} bytes)",
                        limits.max_archive_size
                    ),
                });
                Ok(EntryDecision::Stop)
            }
            Err(err) => {
                on_warning(FileWarning {
                    path: entry_vpath,
                    message: format!("failed to decompress 7z entry: {err}"),
                });
                Ok(EntryDecision::SkipBlock)
            }
        }
    });

    if let Err(err) = res {
        let message = match err {
            SevenZError::PasswordRequired | SevenZError::MaybeBadPassword(_) => {
                "password-protected or encrypted 7z archive skipped".to_owned()
            }
            other => format!("failed to read 7z archive: {other}"),
        };
        on_warning(FileWarning {
            path: archive_vpath.to_owned(),
            message,
        });
    }
}
