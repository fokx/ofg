use std::io::{Read, Seek};

use ::zip::result::ZipError;
use ::zip::ZipArchive;

use crate::archive::{join_virtual_path, read_bounded, ArchiveBudget, ArchiveLimits, BoundedRead};
use crate::error::FileWarning;

#[allow(clippy::too_many_arguments)]
pub fn visit_zip<R, F, W, S>(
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
    let mut archive = match ZipArchive::new(reader) {
        Ok(a) => a,
        Err(err) => {
            on_warning(FileWarning {
                path: archive_vpath.to_owned(),
                message: format!("failed to open zip archive: {err}"),
            });
            return;
        }
    };

    for i in 0..archive.len() {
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

        let entry_err = match archive.by_index(i) {
            Ok(entry) => {
                if entry.is_dir() {
                    continue;
                }

                let entry_name = match entry.name() {
                    Ok(n) => n.into_owned(),
                    Err(err) => {
                        on_warning(FileWarning {
                            path: format!("{archive_vpath}::<entry {i}>"),
                            message: format!("failed to read zip entry name: {err}"),
                        });
                        continue;
                    }
                };
                let entry_vpath = join_virtual_path(archive_vpath, &entry_name);

                if entry.encrypted() {
                    on_warning(FileWarning {
                        path: entry_vpath,
                        message: "password-protected or encrypted archive entry skipped".to_owned(),
                    });
                    continue;
                }

                // Fast-path reject when declared uncompressed size exceeds entry cap.
                if entry.size() > limits.max_entry_size {
                    on_warning(FileWarning {
                        path: entry_vpath,
                        message: format!(
                            "entry skipped: uncompressed size {} exceeds limit ({} bytes)",
                            entry.size(),
                            limits.max_entry_size
                        ),
                    });
                    continue;
                }

                match read_bounded(entry, limits.max_entry_size, budget) {
                    Ok(BoundedRead::Ok(bytes)) => {
                        on_entry(&entry_name, &entry_vpath, bytes, budget);
                    }
                    Ok(BoundedRead::EntryLimitExceeded) => {
                        on_warning(FileWarning {
                            path: entry_vpath,
                            message: format!(
                                "entry skipped: decompressed size exceeds limit ({} bytes)",
                                limits.max_entry_size
                            ),
                        });
                    }
                    Ok(BoundedRead::ArchiveLimitExceeded) => {
                        on_warning(FileWarning {
                            path: entry_vpath,
                            message: format!(
                                "archive size limit reached ({} bytes)",
                                limits.max_archive_size
                            ),
                        });
                        break;
                    }
                    Err(err) => {
                        on_warning(FileWarning {
                            path: entry_vpath,
                            message: format!("failed to decompress zip entry: {err}"),
                        });
                    }
                }
                continue;
            }
            Err(err) => err,
        };

        let name = archive
            .name_for_index(i)
            .and_then(Result::ok)
            .map(|n| join_virtual_path(archive_vpath, n.as_ref()))
            .unwrap_or_else(|| format!("{archive_vpath}::<entry {i}>"));
        let message = match &entry_err {
            ZipError::UnsupportedArchive(msg)
                if msg.to_ascii_lowercase().contains("password")
                    || msg.to_ascii_lowercase().contains("encrypt") =>
            {
                "password-protected or encrypted archive entry skipped".to_owned()
            }
            _ => format!("failed to read zip entry: {entry_err}"),
        };
        on_warning(FileWarning { path: name, message });
    }
}
