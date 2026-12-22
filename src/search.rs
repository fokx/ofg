use std::fs::File;
use std::io::{self, Cursor, Read, Seek, SeekFrom};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Instant;

use grep_matcher::Matcher;
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use grep_searcher::{Searcher, SearcherBuilder, Sink, SinkContext, SinkMatch};
use ignore::overrides::OverrideBuilder;
use ignore::{WalkBuilder, WalkState};

use crate::archive::{self, ArchiveBudget, ArchiveLimits};
use crate::cache::ExtractionCache;
use crate::config::SearchConfig;
use crate::detect::{detect_format, is_archive_type, FileFormat};
use crate::error::{CliError, FileWarning};
use crate::extractor::{self, ExtractedUnit, Location};
use crate::output::OutputWriter;

const HEADER_BYTES: usize = 8192;

#[derive(Debug, Clone)]
pub struct MatchedLine {
    pub line_number: Option<u64>,
    pub text: String,
    pub is_context: bool,
    pub submatches: Vec<(usize, usize)>,
    pub break_before: bool,
}

#[derive(Debug, Clone)]
pub struct UnitMatches {
    pub location: Location,
    pub lines: Vec<MatchedLine>,
}

#[derive(Debug, Default)]
pub struct SearchStats {
    pub files_scanned: AtomicUsize,
    pub files_matched: AtomicUsize,
    pub total_matches: AtomicUsize,
    pub start: Option<Instant>,
}

impl SearchStats {
    pub fn new() -> Self {
        Self {
            files_scanned: AtomicUsize::new(0),
            files_matched: AtomicUsize::new(0),
            total_matches: AtomicUsize::new(0),
            start: Some(Instant::now()),
        }
    }
}

pub fn build_matcher(config: &SearchConfig) -> Result<RegexMatcher, CliError> {
    RegexMatcherBuilder::new()
        .case_insensitive(config.case_insensitive)
        .case_smart(config.smart_case)
        .fixed_strings(config.fixed_strings)
        .word(config.word_regexp)
        .build(&config.pattern)
        .map_err(|e| CliError::InvalidPattern(e.to_string()))
}

fn build_searcher(config: &SearchConfig) -> Searcher {
    SearcherBuilder::new()
        .line_number(true)
        .invert_match(config.invert_match)
        .before_context(config.before_context)
        .after_context(config.after_context)
        .build()
}

struct UnitSink<'a> {
    matcher: &'a RegexMatcher,
    invert_match: bool,
    lines: Vec<MatchedLine>,
    match_count: usize,
    pending_break: bool,
}

impl<'a> Sink for UnitSink<'a> {
    type Error = io::Error;

    fn matched(&mut self, _searcher: &Searcher, mat: &SinkMatch<'_>) -> Result<bool, Self::Error> {
        self.match_count += 1;
        let bytes = mat.bytes();
        let trimmed = strip_line_ending(bytes);
        let mut submatches = Vec::new();
        if !self.invert_match {
            let _ = self.matcher.find_iter(trimmed, |m| {
                submatches.push((m.start(), m.end()));
                true
            });
        }
        let text = String::from_utf8_lossy(trimmed).into_owned();
        let break_before = self.pending_break;
        self.pending_break = false;
        self.lines.push(MatchedLine {
            line_number: mat.line_number(),
            text,
            is_context: false,
            submatches,
            break_before,
        });
        Ok(true)
    }

    fn context(
        &mut self,
        _searcher: &Searcher,
        context: &SinkContext<'_>,
    ) -> Result<bool, Self::Error> {
        let trimmed = strip_line_ending(context.bytes());
        let text = String::from_utf8_lossy(trimmed).into_owned();
        let break_before = self.pending_break;
        self.pending_break = false;
        self.lines.push(MatchedLine {
            line_number: context.line_number(),
            text,
            is_context: true,
            submatches: Vec::new(),
            break_before,
        });
        Ok(true)
    }

    fn context_break(&mut self, _searcher: &Searcher) -> Result<bool, Self::Error> {
        if !self.lines.is_empty() {
            self.pending_break = true;
        }
        Ok(true)
    }
}

fn strip_line_ending(mut bytes: &[u8]) -> &[u8] {
    if let Some(rest) = bytes.strip_suffix(b"\n") {
        bytes = rest;
    }
    if let Some(rest) = bytes.strip_suffix(b"\r") {
        bytes = rest;
    }
    bytes
}

pub fn search_units(
    matcher: &RegexMatcher,
    searcher: &mut Searcher,
    units: &[ExtractedUnit],
    invert_match: bool,
) -> (Vec<UnitMatches>, usize) {
    let mut results = Vec::new();
    let mut total = 0usize;

    for unit in units {
        let mut sink = UnitSink {
            matcher,
            invert_match,
            lines: Vec::new(),
            match_count: 0,
            pending_break: false,
        };
        if searcher
            .search_slice(matcher, unit.text.as_bytes(), &mut sink)
            .is_ok()
            && sink.match_count > 0
        {
            total += sink.match_count;
            results.push(UnitMatches {
                location: unit.location.clone(),
                lines: sink.lines,
            });
        }
    }

    (results, total)
}

fn passes_type_filter(format: FileFormat, include: &[String], exclude: &[String]) -> bool {
    if !include.is_empty() && !include.iter().any(|t| format.matches_type(t)) {
        return false;
    }
    if exclude.iter().any(|t| format.matches_type(t)) {
        return false;
    }
    true
}

fn is_excluded_by_type(format: FileFormat, exclude: &[String]) -> bool {
    exclude.iter().any(|t| format.matches_type(t))
}

fn passes_archive_leaf_type_filter(
    format: FileFormat,
    ancestor_matched_archive_type: bool,
    include: &[String],
    exclude: &[String],
) -> bool {
    if is_excluded_by_type(format, exclude) {
        return false;
    }
    if include.is_empty() {
        return true;
    }
    let has_doc_include = include.iter().any(|t| !is_archive_type(t));
    if has_doc_include {
        include
            .iter()
            .filter(|t| !is_archive_type(t))
            .any(|t| format.matches_type(t))
    } else {
        ancestor_matched_archive_type
    }
}

pub fn search_stdin(
    config: &SearchConfig,
    matcher: &RegexMatcher,
    output: &OutputWriter,
    stats: &SearchStats,
) -> Result<(), CliError> {
    let mut bytes = Vec::new();
    io::stdin().read_to_end(&mut bytes)?;
    stats.files_scanned.fetch_add(1, Ordering::Relaxed);

    let units = extractor::extract(FileFormat::PlainText, &bytes).unwrap_or_default();
    let mut searcher = build_searcher(config);
    let (matches, count) = search_units(matcher, &mut searcher, &units, config.invert_match);

    if count > 0 {
        stats.files_matched.fetch_add(1, Ordering::Relaxed);
        stats.total_matches.fetch_add(count, Ordering::Relaxed);
        let mut buf = output.new_buffer();
        output.write_file_matches(
            &mut buf,
            None,
            FileFormat::PlainText,
            &matches,
            count,
            config,
        );
        output.flush_buffer(&buf);
    }

    Ok(())
}

pub fn search_paths(
    config: &SearchConfig,
    matcher: &RegexMatcher,
    output: &OutputWriter,
    cache: Option<&ExtractionCache>,
    stats: &SearchStats,
) -> Result<(), CliError> {
    let mut builder = WalkBuilder::new(&config.paths[0]);
    for path in &config.paths[1..] {
        builder.add(path);
    }

    builder
        .hidden(!config.hidden)
        .ignore(!config.no_ignore)
        .git_ignore(!config.no_ignore)
        .git_global(!config.no_ignore)
        .git_exclude(!config.no_ignore)
        .max_depth(config.max_depth)
        .threads(config.threads);

    if !config.globs.is_empty() {
        let mut overrides = OverrideBuilder::new(".");
        for glob in &config.globs {
            overrides
                .add(glob)
                .map_err(|e| CliError::InvalidGlob(e.to_string()))?;
        }
        let built = overrides
            .build()
            .map_err(|e| CliError::InvalidGlob(e.to_string()))?;
        builder.overrides(built);
    }

    let found_match = &AtomicBool::new(false);

    builder.build_parallel().run(|| {
        let mut searcher = build_searcher(config);
        let mut buf = output.new_buffer();

        Box::new(move |entry| {
            if config.quiet && found_match.load(Ordering::Relaxed) {
                return WalkState::Quit;
            }

            let entry = match entry {
                Ok(e) => e,
                Err(err) => {
                    output.emit_warning(
                        &FileWarning {
                            path: "<walk>".to_owned(),
                            message: err.to_string(),
                        },
                        config.verbose,
                        config.quiet,
                    );
                    return WalkState::Continue;
                }
            };

            let file_type = match entry.file_type() {
                Some(ft) => ft,
                None => return WalkState::Continue,
            };
            if !file_type.is_file() {
                return WalkState::Continue;
            }

            let path = entry.path();
            let path_display = display_path(path);

            let res = catch_unwind(AssertUnwindSafe(|| {
                process_file(
                    path,
                    &path_display,
                    config,
                    matcher,
                    &mut searcher,
                    output,
                    cache,
                    &mut buf,
                    stats,
                    found_match,
                )
            }));

            if res.is_err() {
                output.emit_warning(
                    &FileWarning {
                        path: path_display,
                        message: "internal parser panic (skipped)".to_owned(),
                    },
                    config.verbose,
                    config.quiet,
                );
            }

            if config.quiet && found_match.load(Ordering::Relaxed) {
                WalkState::Quit
            } else {
                WalkState::Continue
            }
        })
    });

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn process_file(
    path: &Path,
    path_display: &str,
    config: &SearchConfig,
    matcher: &RegexMatcher,
    searcher: &mut Searcher,
    output: &OutputWriter,
    cache: Option<&ExtractionCache>,
    buf: &mut termcolor::Buffer,
    stats: &SearchStats,
    found_match: &AtomicBool,
) {
    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(err) => {
            output.emit_warning(
                &FileWarning {
                    path: path_display.to_owned(),
                    message: err.to_string(),
                },
                config.verbose,
                config.quiet,
            );
            return;
        }
    };

    let mut header = vec![0u8; HEADER_BYTES];
    let n = match file.read(&mut header) {
        Ok(n) => n,
        Err(err) => {
            output.emit_warning(
                &FileWarning {
                    path: path_display.to_owned(),
                    message: err.to_string(),
                },
                config.verbose,
                config.quiet,
            );
            return;
        }
    };
    header.truncate(n);

    let mut format = detect_format(Some(path), &header);
    if (format == FileFormat::Binary || format == FileFormat::Zip) && n == HEADER_BYTES {
        if crate::detect::is_zip_magic(&header) {
            if let Some(ooxml_fmt) = crate::detect::detect_ooxml_from_reader(&mut file) {
                format = ooxml_fmt;
            }
            if let Err(err) = file.seek(SeekFrom::Start(n as u64)) {
                output.emit_warning(
                    &FileWarning {
                        path: path_display.to_owned(),
                        message: err.to_string(),
                    },
                    config.verbose,
                    config.quiet,
                );
                return;
            }
        } else if format == FileFormat::Binary && crate::detect::is_ole2_magic(&header) {
            if let Some(ole2_fmt) = crate::detect::detect_ole2_from_reader(&mut file) {
                format = ole2_fmt;
            }
            if let Err(err) = file.seek(SeekFrom::Start(n as u64)) {
                output.emit_warning(
                    &FileWarning {
                        path: path_display.to_owned(),
                        message: err.to_string(),
                    },
                    config.verbose,
                    config.quiet,
                );
                return;
            }
        }
    }
    if format == FileFormat::Binary {
        return;
    }

    if format.is_archive() {
        if config.no_archives || is_excluded_by_type(format, &config.types_not) {
            return;
        }
        if let Err(err) = file.seek(SeekFrom::Start(0)) {
            output.emit_warning(
                &FileWarning {
                    path: path_display.to_owned(),
                    message: err.to_string(),
                },
                config.verbose,
                config.quiet,
            );
            return;
        }
        let limits = ArchiveLimits {
            max_depth: config.max_archive_depth,
            max_entry_size: config.max_entry_size,
            max_archive_size: config.max_archive_size,
        };
        let mut budget = ArchiveBudget::new(config.max_archive_size);
        let matched_archive_type = config.types.iter().any(|t| format.matches_type(t));
        process_archive_reader(
            format,
            file,
            path_display,
            1,
            limits,
            &mut budget,
            matched_archive_type,
            config,
            matcher,
            searcher,
            output,
            cache,
            buf,
            stats,
            found_match,
        );
        return;
    }

    if !passes_type_filter(format, &config.types, &config.types_not) {
        return;
    }

    // Read remaining bytes of the file.
    if n == HEADER_BYTES {
        if let Err(err) = file.read_to_end(&mut header) {
            output.emit_warning(
                &FileWarning {
                    path: path_display.to_owned(),
                    message: err.to_string(),
                },
                config.verbose,
                config.quiet,
            );
            return;
        }
    }

    search_document_bytes(
        format,
        &header,
        path_display,
        config,
        matcher,
        searcher,
        output,
        cache,
        buf,
        stats,
        found_match,
    );
}

#[allow(clippy::too_many_arguments)]
fn process_archive_reader<R: Read + Seek>(
    format: FileFormat,
    reader: R,
    archive_vpath: &str,
    depth: usize,
    limits: ArchiveLimits,
    budget: &mut ArchiveBudget,
    ancestor_matched_archive_type: bool,
    config: &SearchConfig,
    matcher: &RegexMatcher,
    searcher: &mut Searcher,
    output: &OutputWriter,
    cache: Option<&ExtractionCache>,
    buf: &mut termcolor::Buffer,
    stats: &SearchStats,
    found_match: &AtomicBool,
) {
    if depth > limits.max_depth {
        output.emit_warning(
            &FileWarning {
                path: archive_vpath.to_owned(),
                message: format!(
                    "archive nesting depth exceeded limit ({})",
                    limits.max_depth
                ),
            },
            config.verbose,
            config.quiet,
        );
        return;
    }

    let mut on_warning = |warning: FileWarning| {
        output.emit_warning(&warning, config.verbose, config.quiet);
    };

    let should_stop = || config.quiet && found_match.load(Ordering::Relaxed);

    let mut on_entry = |entry_name: &str,
                        entry_vpath: &str,
                        entry_bytes: Vec<u8>,
                        budget: &mut ArchiveBudget| {
        if should_stop() {
            return;
        }

        let entry_format = detect_format(Some(Path::new(entry_name)), &entry_bytes);
        if entry_format.is_archive() {
            if config.no_archives || is_excluded_by_type(entry_format, &config.types_not) {
                return;
            }
            let next_matched_archive_type = ancestor_matched_archive_type
                || config.types.iter().any(|t| entry_format.matches_type(t));
            process_archive_reader(
                entry_format,
                Cursor::new(entry_bytes),
                entry_vpath,
                depth + 1,
                limits,
                budget,
                next_matched_archive_type,
                config,
                matcher,
                searcher,
                output,
                cache,
                buf,
                stats,
                found_match,
            );
            return;
        }

        if entry_format == FileFormat::Binary {
            return;
        }

        if !passes_archive_leaf_type_filter(
            entry_format,
            ancestor_matched_archive_type,
            &config.types,
            &config.types_not,
        ) {
            return;
        }

        let res = catch_unwind(AssertUnwindSafe(|| {
            search_document_bytes(
                entry_format,
                &entry_bytes,
                entry_vpath,
                config,
                matcher,
                searcher,
                output,
                cache,
                buf,
                stats,
                found_match,
            )
        }));
        if res.is_err() {
            output.emit_warning(
                &FileWarning {
                    path: entry_vpath.to_owned(),
                    message: "internal parser panic (skipped)".to_owned(),
                },
                config.verbose,
                config.quiet,
            );
        }
    };

    let res = catch_unwind(AssertUnwindSafe(|| {
        archive::visit_archive(
            format,
            reader,
            archive_vpath,
            limits,
            budget,
            &mut on_entry,
            &mut on_warning,
            &should_stop,
        );
    }));

    if res.is_err() {
        output.emit_warning(
            &FileWarning {
                path: archive_vpath.to_owned(),
                message: "internal archive parser panic (skipped)".to_owned(),
            },
            config.verbose,
            config.quiet,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn search_document_bytes(
    format: FileFormat,
    bytes: &[u8],
    path_display: &str,
    config: &SearchConfig,
    matcher: &RegexMatcher,
    searcher: &mut Searcher,
    output: &OutputWriter,
    cache: Option<&ExtractionCache>,
    buf: &mut termcolor::Buffer,
    stats: &SearchStats,
    found_match: &AtomicBool,
) {
    stats.files_scanned.fetch_add(1, Ordering::Relaxed);

    let units = if let Some(c) = cache.filter(|_| ExtractionCache::is_cacheable(format)) {
        if let Some(cached) = c.get(format, bytes) {
            cached
        } else {
            let extracted = match extractor::extract(format, bytes) {
                Ok(u) => u,
                Err(msg) => {
                    output.emit_warning(
                        &FileWarning {
                            path: path_display.to_owned(),
                            message: msg,
                        },
                        config.verbose,
                        config.quiet,
                    );
                    return;
                }
            };
            c.put(format, bytes, &extracted);
            extracted
        }
    } else {
        match extractor::extract(format, bytes) {
            Ok(u) => u,
            Err(msg) => {
                output.emit_warning(
                    &FileWarning {
                        path: path_display.to_owned(),
                        message: msg,
                    },
                    config.verbose,
                    config.quiet,
                );
                return;
            }
        }
    };

    let (matches, count) = search_units(matcher, searcher, &units, config.invert_match);
    if count == 0 {
        return;
    }

    stats.files_matched.fetch_add(1, Ordering::Relaxed);
    stats.total_matches.fetch_add(count, Ordering::Relaxed);
    found_match.store(true, Ordering::Relaxed);

    if config.quiet {
        return;
    }

    buf.clear();
    output.write_file_matches(buf, Some(path_display), format, &matches, count, config);
    output.flush_buffer(buf);
}

fn display_path(path: &Path) -> String {
    let s = path.display().to_string();
    s.strip_prefix("./").unwrap_or(&s).to_owned()
}
