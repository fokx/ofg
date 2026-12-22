use std::io::{Read, Seek};

use unarc_rs::error::ArchiveError;
use unarc_rs::unified::{ArchiveFormat, ArchiveOptions, UnifiedArchive};

use crate::archive::{join_virtual_path, ArchiveBudget, ArchiveLimits};
use crate::error::FileWarning;

#[allow(clippy::too_many_arguments)]
pub fn visit_rar<R, F, W, S>(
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
    let options = ArchiveOptions::new()
        .with_max_entry_size(Some(limits.max_entry_size))
        .with_max_total_size(Some(budget.remaining()));

    let mut archive = match UnifiedArchive::open_with_format_and_options(
        reader,
        ArchiveFormat::Rar,
        options,
    ) {
        Ok(a) => a,
        Err(err) => {
            on_warning(FileWarning {
                path: archive_vpath.to_owned(),
                message: format_rar_error(&err),
            });
            return;
        }
    };

    loop {
        if should_stop() {
            break;
        }
        if budget.is_exhausted() {
            on_warning(FileWarning {
                path: archive_vpath.to_owned(),
                message: format!("archive size limit reached ({} bytes)", limits.max_archive_size),
            });
            break;
        }

        let entry = match archive.next_entry() {
            Ok(Some(e)) => e,
            Ok(None) => break,
            Err(err) => {
                on_warning(FileWarning {
                    path: archive_vpath.to_owned(),
                    message: format_rar_error(&err),
                });
                break;
            }
        };

        if entry.is_directory() {
            continue;
        }

        let entry_name = entry.name().to_owned();
        let entry_vpath = join_virtual_path(archive_vpath, &entry_name);

        if entry.is_encrypted() {
            on_warning(FileWarning {
                path: entry_vpath,
                message: "password-protected or encrypted archive entry skipped".to_owned(),
            });
            let _ = archive.skip(&entry);
            continue;
        }

        if entry.original_size() > limits.max_entry_size {
            on_warning(FileWarning {
                path: entry_vpath,
                message: format!(
                    "entry skipped: uncompressed size {} exceeds limit ({} bytes)",
                    entry.original_size(),
                    limits.max_entry_size
                ),
            });
            let _ = archive.skip(&entry);
            continue;
        }

        let remaining = budget.remaining();
        let read_opts = ArchiveOptions::new()
            .with_max_entry_size(Some(limits.max_entry_size.min(remaining)))
            .with_max_total_size(Some(remaining));

        match archive.read_with_options(&entry, &read_opts) {
            Ok(bytes) => {
                let len = bytes.len() as u64;
                if len > limits.max_entry_size {
                    on_warning(FileWarning {
                        path: entry_vpath,
                        message: format!(
                            "entry skipped: decompressed size exceeds limit ({} bytes)",
                            limits.max_entry_size
                        ),
                    });
                    continue;
                }
                if len > remaining {
                    budget.charge(remaining);
                    on_warning(FileWarning {
                        path: entry_vpath,
                        message: format!(
                            "archive size limit reached ({} bytes)",
                            limits.max_archive_size
                        ),
                    });
                    break;
                }
                budget.charge(len);
                on_entry(&entry_name, &entry_vpath, bytes, budget);
            }
            Err(err) => {
                let is_limit = matches!(err, ArchiveError::SizeLimitExceeded { .. });
                let hit_archive_budget = is_limit && budget.remaining() < limits.max_entry_size;
                on_warning(FileWarning {
                    path: entry_vpath,
                    message: if hit_archive_budget {
                        format!("archive size limit reached ({} bytes)", limits.max_archive_size)
                    } else {
                        format_rar_error(&err)
                    },
                });
                if hit_archive_budget {
                    break;
                }
            }
        }
    }
}

fn format_rar_error(err: &ArchiveError) -> String {
    match err {
        ArchiveError::EncryptionRequired { .. }
        | ArchiveError::PasswordRequired { .. }
        | ArchiveError::InvalidPassword { .. } => {
            "password-protected or encrypted rar archive/entry skipped".to_owned()
        }
        ArchiveError::SizeLimitExceeded { limit, .. } => {
            format!("entry skipped: decompressed size exceeds limit ({limit} bytes)")
        }
        other => format!("failed to read rar archive: {other}"),
    }
}
