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

    /// Only search files of TYPE (e.g., txt, html, docx, xlsx, pptx, doc, xls, ppt, office, pdf)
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

    // --- Utility ---
    /// Print supported formats and type aliases, then exit 0
    #[arg(long = "list-formats")]
    pub list_formats: bool,

    /// Print non-fatal per-file warnings to stderr
    #[arg(long = "verbose")]
    pub verbose: bool,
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
}
