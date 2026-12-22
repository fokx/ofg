use std::fs;
use std::io::IsTerminal;
use std::path::PathBuf;

use crate::cli::{Cli, ColorChoice as CliColorChoice};
use crate::detect::is_known_type;
use crate::error::CliError;

#[derive(Debug, Clone)]
pub struct SearchConfig {
    pub pattern: String,
    pub paths: Vec<PathBuf>,
    pub search_stdin: bool,

    // Pattern / matching
    pub case_insensitive: bool,
    pub smart_case: bool,
    pub fixed_strings: bool,
    pub word_regexp: bool,
    pub invert_match: bool,

    // Output
    pub show_line_numbers: bool,
    pub count: bool,
    pub files_with_matches: bool,
    pub before_context: usize,
    pub after_context: usize,
    pub color: termcolor::ColorChoice,
    pub json: bool,
    pub stats: bool,
    pub quiet: bool,
    pub verbose: bool,
    pub use_cache: bool,

    // Traversal / filtering
    pub globs: Vec<String>,
    pub types: Vec<String>,
    pub types_not: Vec<String>,
    pub hidden: bool,
    pub no_ignore: bool,
    pub max_depth: Option<usize>,
    pub threads: usize,

    // Archives
    pub no_archives: bool,
    pub max_archive_depth: usize,
    pub max_entry_size: u64,
    pub max_archive_size: u64,
}

impl SearchConfig {
    pub fn from_cli(cli: Cli) -> Result<Self, CliError> {
        let pattern = cli.pattern.ok_or(CliError::MissingPattern)?;

        // Validate -t / -T type names up front.
        let types = normalize_and_validate_types(cli.types)?;
        let types_not = normalize_and_validate_types(cli.types_not)?;

        // Case sensitivity: -s overrides -i and -S.
        let (case_insensitive, smart_case) = if cli.case_sensitive {
            (false, false)
        } else if cli.ignore_case {
            (true, false)
        } else if cli.smart_case {
            (false, true)
        } else {
            (false, false)
        };

        let before_context = cli.before_context.or(cli.context).unwrap_or(0);
        let after_context = cli.after_context.or(cli.context).unwrap_or(0);

        let stdout_is_tty = std::io::stdout().is_terminal();
        let show_line_numbers = if cli.line_number {
            true
        } else if cli.no_line_number {
            false
        } else {
            stdout_is_tty
        };

        let color = if cli.json {
            termcolor::ColorChoice::Never
        } else {
            match cli.color {
                CliColorChoice::Always => termcolor::ColorChoice::Always,
                CliColorChoice::Never => termcolor::ColorChoice::Never,
                CliColorChoice::Auto => {
                    if stdout_is_tty {
                        termcolor::ColorChoice::Auto
                    } else {
                        termcolor::ColorChoice::Never
                    }
                }
            }
        };

        let search_stdin = cli.paths.is_empty() && !std::io::stdin().is_terminal();
        let paths = if search_stdin {
            Vec::new()
        } else if cli.paths.is_empty() {
            vec![PathBuf::from(".")]
        } else {
            for p in &cli.paths {
                fs::metadata(p).map_err(|source| CliError::InvalidPath {
                    path: p.clone(),
                    source,
                })?;
            }
            cli.paths
        };

        Ok(Self {
            pattern,
            paths,
            search_stdin,
            case_insensitive,
            smart_case,
            fixed_strings: cli.fixed_strings,
            word_regexp: cli.word_regexp,
            invert_match: cli.invert_match,
            show_line_numbers,
            count: cli.count,
            files_with_matches: cli.files_with_matches,
            before_context,
            after_context,
            color,
            json: cli.json,
            stats: cli.stats,
            quiet: cli.quiet,
            verbose: cli.verbose,
            use_cache: !cli.no_cache,
            globs: cli.glob,
            types,
            types_not,
            hidden: cli.hidden,
            no_ignore: cli.no_ignore,
            max_depth: cli.max_depth,
            threads: cli.threads.unwrap_or(0),
            no_archives: cli.no_archives,
            max_archive_depth: cli.max_archive_depth,
            max_entry_size: cli.max_entry_size,
            max_archive_size: cli.max_archive_size,
        })
    }
}

fn normalize_and_validate_types(raw: Vec<String>) -> Result<Vec<String>, CliError> {
    let mut out = Vec::with_capacity(raw.len());
    for ty in raw {
        let lower = ty.to_ascii_lowercase();
        if !is_known_type(&lower) {
            return Err(CliError::UnknownType(ty));
        }
        out.push(lower);
    }
    Ok(out)
}
