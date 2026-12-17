use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::file::{Anchors, Source};
use super::span::{hash_content, read_source, BrokenReason};

/// Worst-last: the status of an procedure is the maximum of its sources' statuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Fresh,
    Pending,
    Stale,
    Broken,
}

impl Status {
    pub fn text(self) -> &'static str {
        match self {
            Status::Fresh => "FRESH",
            Status::Pending => "PENDING",
            Status::Stale => "STALE",
            Status::Broken => "BROKEN",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceStatus {
    Fresh,
    Stale { actual_sha256: String },
    Broken(BrokenReason),
}

impl SourceStatus {
    pub fn status(&self) -> Status {
        match self {
            SourceStatus::Fresh => Status::Fresh,
            SourceStatus::Stale { .. } => Status::Stale,
            SourceStatus::Broken(_) => Status::Broken,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceCheck {
    pub source: Source,
    pub status: SourceStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcedureCheck {
    pub id: String,
    pub status: Status,
    pub sources: Vec<SourceCheck>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    pub procedures: Vec<ProcedureCheck>,
    pub orphans: Vec<String>,
    pub unanchored: Vec<String>,
}

impl Report {
    /// The number of procedures with `status`.
    pub fn count(&self, status: Status) -> usize {
        self.procedures
            .iter()
            .filter(|procedure| procedure.status == status)
            .count()
    }
}

/// Checks `anchors` against the source files and against the map's procedure IDs.
///
/// `procedures` holds the anchored procedures that exist in the map, in ID order; an
/// procedure with no sources is BROKEN. `orphans` are anchored IDs missing from the map,
/// and `unanchored` are map IDs missing from the anchors, both sorted. Each distinct
/// source path is read at most once.
pub fn check(repo_root: &Path, anchors: &Anchors, procedure_ids: &BTreeSet<String>) -> Report {
    let mut contents: BTreeMap<&str, Result<Vec<u8>, BrokenReason>> = BTreeMap::new();
    let mut report = Report::default();
    for (id, sources) in &anchors.procedures {
        if !procedure_ids.contains(id) {
            report.orphans.push(id.clone());
            continue;
        }
        let checks: Vec<SourceCheck> = sources
            .iter()
            .map(|source| {
                let bytes = contents
                    .entry(source.path.as_str())
                    .or_insert_with(|| read_source(repo_root, &source.path));
                SourceCheck {
                    source: source.clone(),
                    status: classify(source, bytes),
                }
            })
            .collect();
        let status = checks
            .iter()
            .map(|check| check.status.status())
            .max()
            .unwrap_or(Status::Broken);
        report.procedures.push(ProcedureCheck {
            id: id.clone(),
            status,
            sources: checks,
        });
    }
    report.unanchored = procedure_ids
        .iter()
        .filter(|id| !anchors.procedures.contains_key(*id))
        .cloned()
        .collect();
    report
}

fn classify(source: &Source, bytes: &Result<Vec<u8>, BrokenReason>) -> SourceStatus {
    match bytes
        .as_ref()
        .map_err(Clone::clone)
        .and_then(|bytes| hash_content(bytes, source.span))
    {
        Ok(actual) if actual == source.sha256 => SourceStatus::Fresh,
        Ok(actual_sha256) => SourceStatus::Stale { actual_sha256 },
        Err(reason) => SourceStatus::Broken(reason),
    }
}
