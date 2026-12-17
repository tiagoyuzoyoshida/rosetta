use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use sha2::{Digest, Sha256};

/// An inclusive, 1-based line range. Invariant: `1 <= start_line <= end_line`,
/// which holds by construction because only `LineSpan::new` builds a span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineSpan {
    start_line: usize,
    end_line: usize,
}

/// Why a line span was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineSpanError {
    ZeroStart,
    StartAfterEnd { start_line: usize, end_line: usize },
}

impl fmt::Display for LineSpanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LineSpanError::ZeroStart => write!(f, "start_line must be at least 1"),
            LineSpanError::StartAfterEnd {
                start_line,
                end_line,
            } => write!(f, "start_line {start_line} is after end_line {end_line}"),
        }
    }
}

impl std::error::Error for LineSpanError {}

impl LineSpan {
    /// Builds a span, enforcing `1 <= start_line <= end_line`.
    pub fn new(start_line: usize, end_line: usize) -> Result<LineSpan, LineSpanError> {
        if start_line == 0 {
            return Err(LineSpanError::ZeroStart);
        }
        if start_line > end_line {
            return Err(LineSpanError::StartAfterEnd {
                start_line,
                end_line,
            });
        }
        Ok(LineSpan {
            start_line,
            end_line,
        })
    }

    pub fn start_line(&self) -> usize {
        self.start_line
    }

    pub fn end_line(&self) -> usize {
        self.end_line
    }
}

/// Why an anchor cannot be compared with its source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrokenReason {
    FileMissing,
    Unreadable(String),
    SpanOutOfRange { line_count: usize },
}

impl BrokenReason {
    /// The stable `reason` value of `rosetta status --json`.
    pub fn code(&self) -> &'static str {
        match self {
            BrokenReason::FileMissing => "file_missing",
            BrokenReason::Unreadable(_) => "unreadable",
            BrokenReason::SpanOutOfRange { .. } => "span_out_of_range",
        }
    }
}

impl fmt::Display for BrokenReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BrokenReason::FileMissing => write!(f, "file missing"),
            BrokenReason::Unreadable(message) => write!(f, "unreadable: {message}"),
            BrokenReason::SpanOutOfRange { line_count } => {
                let noun = if *line_count == 1 { "line" } else { "lines" };
                write!(f, "span past end of file ({line_count} {noun})")
            }
        }
    }
}

/// Hashes the inclusive line `span` of `path` (relative to `repo_root`) as lowercase
/// hex SHA-256.
///
/// Lines end after each `\n` and keep their line ending; a final segment
/// without `\n` is a line; an empty file has no lines. Fails with
/// `FileMissing`, `Unreadable`, or `SpanOutOfRange` when the span ends past the
/// last line.
pub fn hash_span(repo_root: &Path, path: &str, span: LineSpan) -> Result<String, BrokenReason> {
    hash_content(&read_source(repo_root, path)?, span)
}

pub(super) fn read_source(repo_root: &Path, path: &str) -> Result<Vec<u8>, BrokenReason> {
    fs::read(repo_root.join(path)).map_err(|error| match error.kind() {
        ErrorKind::NotFound => BrokenReason::FileMissing,
        _ => BrokenReason::Unreadable(error.to_string()),
    })
}

/// Hashes the inclusive line `span` of `bytes` as lowercase hex SHA-256.
///
/// Fails with `SpanOutOfRange` when the span ends past the last line.
pub fn hash_content(bytes: &[u8], span: LineSpan) -> Result<String, BrokenReason> {
    let mut hasher = Sha256::new();
    hasher.update(span_bytes(bytes, span)?);
    Ok(hasher
        .finalize()
        .iter()
        .fold(String::new(), |mut hex, byte| {
            hex.push_str(&format!("{byte:02x}"));
            hex
        }))
}

/// The one place that defines which bytes a span covers (invariant I3).
fn span_bytes(bytes: &[u8], span: LineSpan) -> Result<&[u8], BrokenReason> {
    let lines: Vec<&[u8]> = bytes.split_inclusive(|&byte| byte == b'\n').collect();
    if span.end_line() > lines.len() {
        return Err(BrokenReason::SpanOutOfRange {
            line_count: lines.len(),
        });
    }
    let start: usize = lines[..span.start_line() - 1]
        .iter()
        .map(|line| line.len())
        .sum();
    let end: usize = lines[..span.end_line()].iter().map(|line| line.len()).sum();
    Ok(&bytes[start..end])
}
