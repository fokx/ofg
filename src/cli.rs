use std::path::PathBuf;

use clap::{Parser, ValueEnum};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Default)]
pub enum ColorChoice {
    #[default]
    Auto,
    Always,
    Never,
}

#[derive(Parser, Debug)]
#[command(
    name = "ofg",
    version,
    about = "Fast, self-contained Office and document grep"
)]
pub struct Cli {
    /// Regular expression or literal pattern to search for
    pub pattern: Option<String>,

    /// Files or directories to search (defaults to '.' or stdin when piped)
    pub paths: Vec<PathBuf>,

    // --- Pattern & matching ---
    /// Case-insensitive matching
    #[arg(short = 'i', long = "ignore-case")]
    pub ignore_case: bool,

    /// Case-sensitive matching (overrides -i and -S)
    #[arg(short = 's', long = "case-sensitive")]
    pub case_sensitive: bool,

    /// Case-insensitive if pattern is all lowercase, otherwise case-sensitive
    #[arg(short = 'S', long = "smart-case")]
    pub smart_case: bool,

    /// Treat pattern as a literal string rather than a regex
    #[arg(short = 'F', long = "fixed-strings")]
    pub fixed_strings: bool,

    /// Match whole words only
    #[arg(short = 'w', long = "word-regexp")]
    pub word_regexp: bool,

    /// Select non-matching lines
    #[arg(short = 'v', long = "invert-match")]
    pub invert_match: bool,

    // --- Output control ---
    /// Show 1-based line numbers within text units (default on for TTY)
    #[arg(short = 'n', long = "line-number")]
    pub line_number: bool,

    /// Suppress line numbers
    #[arg(short = 'N', long = "no-line-number")]
    pub no_line_number: bool,

    /// Print only the count of matching lines per file
    #[arg(short = 'c', long = "count")]
    pub count: bool,

    /// Print only paths of files with matches
    #[arg(short = 'l', long = "files-with-matches")]
    pub files_with_matches: bool,

    /// Print N lines before and after each match
    #[arg(short = 'C', long = "context")]
    pub context: Option<usize>,

    /// Print N lines after each match
    #[arg(short = 'A', long = "after-context")]
    pub after_context: Option<usize>,

    /// Print N lines before each match
    #[arg(short = 'B', long = "before-context")]
    pub before_context: Option<usize>,

    /// Colorize output
    #[arg(long = "color", value_enum, default_value_t = ColorChoice::Auto)]
    pub color: ColorChoice,

    /// Emit matches, warnings, and summary as newline-delimited JSON (NDJSON)
    #[arg(long = "json")]
    pub json: bool,

    /// Print search statistics to stderr
    #[arg(long = "stats")]
    pub stats: bool,

    /// Suppress normal output; exit 0 on first match
    #[arg(short = 'q', long = "quiet")]
    pub quiet: bool,

    // --- File filtering & traversal ---
    /// Include or exclude files matching glob (prefix '!' to exclude)
    #[arg(short = 'g', long = "glob")]
    pub glob: Vec<String>,

    /// Only search files of TYPE (e.g., txt, html, docx, xlsx, pptx, doc, xls, ppt, office, pdf, zip, 7z, rar, archive)
    #[arg(short = 't', long = "type")]
    pub types: Vec<String>,

    /// Exclude files of TYPE
    #[arg(short = 'T', long = "type-not")]
    pub types_not: Vec<String>,

    /// Search hidden files and directories
    #[arg(long = "hidden")]
    pub hidden: bool,

    /// Do not respect .gitignore / .ignore files
    #[arg(long = "no-ignore")]
    pub no_ignore: bool,

    /// Maximum directory traversal depth
    #[arg(long = "max-depth")]
    pub max_depth: Option<usize>,

    /// Number of worker threads (0 = automatic)
    #[arg(short = 'j', long = "threads")]
    pub threads: Option<usize>,

    // --- Archive controls ---
    /// Do not descend into .zip, .7z, or .rar archives
    #[arg(long = "no-archives")]
    pub no_archives: bool,

    /// Maximum nested archive recursion depth
    #[arg(long = "max-archive-depth", default_value_t = 5)]
    pub max_archive_depth: usize,

    /// Maximum uncompressed size per archive entry (e.g., 100M, 512K, 1G)
    #[arg(long = "max-entry-size", value_name = "BYTES", default_value = "100M", value_parser = parse_byte_size)]
    pub max_entry_size: u64,

    /// Maximum total decompressed bytes per top-level archive (e.g., 500M, 1G)
    #[arg(long = "max-archive-size", value_name = "BYTES", default_value = "500M", value_parser = parse_byte_size)]
    pub max_archive_size: u64,

    // --- Utility ---
    /// Enable extraction cache (default when cache directory is writable)
    #[arg(long = "cache", overrides_with = "no_cache")]
    pub cache: bool,

    /// Disable extraction cache
    #[arg(long = "no-cache", overrides_with = "cache")]
    pub no_cache: bool,

    /// Generate shell completions for SHELL and exit 0
    #[arg(long = "completions", value_name = "SHELL")]
    pub completions: Option<clap_complete::Shell>,

    /// Print supported formats and type aliases, then exit 0
    #[arg(long = "list-formats")]
    pub list_formats: bool,

    /// Print non-fatal per-file warnings to stderr
    #[arg(long = "verbose")]
    pub verbose: bool,
}

/// Parse a byte size string with optional binary unit suffix (B, K/KB/KiB, M/MB/MiB, G/GB/GiB).
pub fn parse_byte_size(input: &str) -> Result<u64, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("byte size cannot be empty".to_owned());
    }

    let split_idx = trimmed
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(trimmed.len());
    let (num_str, suffix_str) = trimmed.split_at(split_idx);
    if num_str.is_empty() {
        return Err(format!("invalid byte size: '{input}'"));
    }

    let value: u64 = num_str
        .parse()
        .map_err(|_| format!("invalid byte size number: '{input}'"))?;

    let multiplier: u64 = match suffix_str.trim().to_ascii_lowercase().as_str() {
        "" | "b" => 1,
        "k" | "kb" | "kib" => 1024,
        "m" | "mb" | "mib" => 1024 * 1024,
        "g" | "gb" | "gib" => 1024 * 1024 * 1024,
        _ => return Err(format!("unknown byte size suffix in '{input}'")),
    };

    value
        .checked_mul(multiplier)
        .ok_or_else(|| format!("byte size overflow: '{input}'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_core_flags() {
        let cli = Cli::try_parse_from([
            "ofg", "-i", "-S", "-F", "-w", "-n", "-c", "-l", "-A", "2", "-B", "1", "-C", "3", "-g",
            "*.txt", "-g", "!*.log", "-t", "html", "-T", "txt", "--hidden", "--no-ignore",
            "needle", "docs",
        ])
        .unwrap();

        assert!(cli.ignore_case);
        assert!(cli.smart_case);
        assert!(cli.fixed_strings);
        assert!(cli.word_regexp);
        assert!(cli.line_number);
        assert!(cli.count);
        assert!(cli.files_with_matches);
        assert_eq!(cli.after_context, Some(2));
        assert_eq!(cli.before_context, Some(1));
        assert_eq!(cli.context, Some(3));
        assert_eq!(cli.glob, vec!["*.txt", "!*.log"]);
        assert_eq!(cli.types, vec!["html"]);
        assert_eq!(cli.types_not, vec!["txt"]);
        assert!(cli.hidden);
        assert!(cli.no_ignore);
        assert_eq!(cli.pattern.as_deref(), Some("needle"));
        assert_eq!(cli.paths, vec![PathBuf::from("docs")]);
    }

    #[test]
    fn parse_list_formats_without_pattern() {
        let cli = Cli::try_parse_from(["ofg", "--list-formats"]).unwrap();
        assert!(cli.list_formats);
        assert!(cli.pattern.is_none());
    }

    #[test]
    fn parse_byte_size_variants() {
        assert_eq!(parse_byte_size("0").unwrap(), 0);
        assert_eq!(parse_byte_size("42").unwrap(), 42);
        assert_eq!(parse_byte_size("512B").unwrap(), 512);
        assert_eq!(parse_byte_size("10k").unwrap(), 10 * 1024);
        assert_eq!(parse_byte_size("10KB").unwrap(), 10 * 1024);
        assert_eq!(parse_byte_size("10KiB").unwrap(), 10 * 1024);
        assert_eq!(parse_byte_size("100M").unwrap(), 100 * 1024 * 1024);
        assert_eq!(parse_byte_size("2mb").unwrap(), 2 * 1024 * 1024);
        assert_eq!(parse_byte_size("1G").unwrap(), 1024 * 1024 * 1024);
        assert_eq!(parse_byte_size("1GiB").unwrap(), 1024 * 1024 * 1024);

        assert!(parse_byte_size("").is_err());
        assert!(parse_byte_size("M").is_err());
        assert!(parse_byte_size("-5M").is_err());
        assert!(parse_byte_size("10T").is_err());
        assert!(parse_byte_size("10abc").is_err());
        assert!(parse_byte_size("999999999999G").is_err());
    }

    #[test]
    fn parse_archive_flags_defaults_and_overrides() {
        let cli = Cli::try_parse_from(["ofg", "needle"]).unwrap();
        assert!(!cli.no_archives);
        assert_eq!(cli.max_archive_depth, 5);
        assert_eq!(cli.max_entry_size, 100 * 1024 * 1024);
        assert_eq!(cli.max_archive_size, 500 * 1024 * 1024);

        let cli = Cli::try_parse_from([
            "ofg",
            "--no-archives",
            "--max-archive-depth",
            "2",
            "--max-entry-size",
            "4K",
            "--max-archive-size",
            "1M",
            "needle",
        ])
        .unwrap();
        assert!(cli.no_archives);
        assert_eq!(cli.max_archive_depth, 2);
        assert_eq!(cli.max_entry_size, 4 * 1024);
        assert_eq!(cli.max_archive_size, 1024 * 1024);

        assert!(Cli::try_parse_from(["ofg", "--max-entry-size", "bogus", "needle"]).is_err());
    }

    #[test]
    fn parse_phase6_flags() {
        let cli = Cli::try_parse_from(["ofg", "--json", "--cache", "needle"]).unwrap();
        assert!(cli.json);
        assert!(cli.cache);
        assert!(!cli.no_cache);

        let cli = Cli::try_parse_from(["ofg", "--cache", "--no-cache", "needle"]).unwrap();
        assert!(!cli.cache);
        assert!(cli.no_cache);

        let cli = Cli::try_parse_from(["ofg", "--completions", "bash"]).unwrap();
        assert_eq!(cli.completions, Some(clap_complete::Shell::Bash));
        assert!(cli.pattern.is_none());
    }
}
