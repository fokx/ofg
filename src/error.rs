use std::fmt;
use std::io;
use std::path::PathBuf;

/// Fatal CLI or configuration errors (mapped to exit code 2).
#[derive(Debug)]
pub enum CliError {
    MissingPattern,
    InvalidPattern(String),
    InvalidGlob(String),
    InvalidPath { path: PathBuf, source: io::Error },
    UnknownType(String),
    Io(io::Error),
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CliError::MissingPattern => write!(f, "missing search pattern"),
            CliError::InvalidPattern(msg) => write!(f, "invalid pattern: {msg}"),
            CliError::InvalidGlob(msg) => write!(f, "invalid glob: {msg}"),
            CliError::InvalidPath { path, source } => {
                write!(f, "{}: {source}", path.display())
            }
            CliError::UnknownType(ty) => write!(f, "unknown file type: {ty}"),
            CliError::Io(err) => write!(f, "I/O error: {err}"),
        }
    }
}

impl std::error::Error for CliError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            CliError::InvalidPath { source, .. } => Some(source),
            CliError::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<io::Error> for CliError {
    fn from(err: io::Error) -> Self {
        CliError::Io(err)
    }
}

/// Non-fatal per-file warning (emitted to stderr under `--verbose`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileWarning {
    pub path: String,
    pub message: String,
}

impl fmt::Display for FileWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.message)
    }
}
