pub mod check;
pub mod file;
pub mod ignore;
pub mod span;
pub mod unmapped;
pub mod write;

pub use check::{check, ProcedureCheck, Report, SourceCheck, SourceStatus, Status};
pub use file::{parse_anchors, read_anchors, Anchors, Source, ANCHORS_PATH, ANCHORS_VERSION};
pub use ignore::{load_rules, IgnoreError, IgnoreRules, IGNORE_PATH};
pub use span::{hash_content, hash_span, BrokenReason, LineSpan, LineSpanError};
pub use unmapped::{code_files, coverage, find_unmapped, inspect, CodeFile, Coverage};
pub use write::{set_sources, WriteError};

/// A problem in `.rosetta/` found while checking anchors. Same shape and meaning as
/// `map::Problem` (line 0 is the whole file); `anchor/` may not depend on `map/` (4.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub file: String,
    pub line: usize,
    pub message: String,
}
