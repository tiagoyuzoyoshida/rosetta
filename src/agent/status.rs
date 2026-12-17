use serde::Serialize;

use super::check::Checked;
use crate::anchor::{SourceCheck, SourceStatus, Status};
use crate::map::{Graph, Kind};

const STATUS_JSON_VERSION: u32 = 5;

#[derive(Serialize)]
struct StatusJson<'a> {
    version: u32,
    summary: Summary,
    procedures: Vec<ProcedureJson<'a>>,
    orphans: &'a [String],
    unanchored: &'a [String],
    problems: Vec<ProblemJson<'a>>,
    unmapped: &'a [String],
}

#[derive(Serialize)]
struct Summary {
    fresh: usize,
    stale: usize,
    broken: usize,
}

#[derive(Serialize)]
struct ProcedureJson<'a> {
    id: &'a str,
    kind: &'static str,
    status: &'static str,
    sources: Vec<SourceJson<'a>>,
}

#[derive(Serialize)]
struct SourceJson<'a> {
    path: &'a str,
    start_line: usize,
    end_line: usize,
    status: &'static str,
    expected_sha256: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    actual_sha256: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    detail: Option<String>,
}

#[derive(Serialize)]
struct ProblemJson<'a> {
    file: &'a str,
    line: usize,
    message: &'a str,
}

impl<'a> From<&'a SourceCheck> for SourceJson<'a> {
    fn from(check: &'a SourceCheck) -> Self {
        let (actual_sha256, reason, detail) = match &check.status {
            SourceStatus::Fresh => (None, None, None),
            SourceStatus::Stale { actual_sha256 } => (Some(actual_sha256.as_str()), None, None),
            SourceStatus::Broken(broken) => (None, Some(broken.code()), Some(broken.to_string())),
        };
        SourceJson {
            path: &check.source.path,
            start_line: check.source.span.start_line(),
            end_line: check.source.span.end_line(),
            status: check.status.status().text(),
            expected_sha256: &check.source.sha256,
            actual_sha256,
            reason,
            detail,
        }
    }
}

/// The `rosetta status --json` document of `PROJECT.md` 6.5, ending in a newline.
pub fn status_json(checked: &Checked) -> String {
    let report = &checked.report;
    let graph = Graph::new(&checked.map);
    let document = StatusJson {
        version: STATUS_JSON_VERSION,
        summary: Summary {
            fresh: report.count(Status::Fresh),
            stale: report.count(Status::Stale),
            broken: report.count(Status::Broken),
        },
        procedures: report
            .procedures
            .iter()
            .map(|procedure| ProcedureJson {
                id: &procedure.id,
                kind: match graph.procedure(&procedure.id).map(|found| found.kind) {
                    Some(Kind::Entry) => "entry",
                    Some(Kind::Data) => "data",
                    Some(Kind::Operation) | None => "operation",
                },
                status: procedure.status.text(),
                sources: procedure.sources.iter().map(SourceJson::from).collect(),
            })
            .collect(),
        orphans: &report.orphans,
        unanchored: &report.unanchored,
        problems: checked
            .problems
            .iter()
            .map(|problem| ProblemJson {
                file: &problem.file,
                line: problem.line,
                message: &problem.message,
            })
            .collect(),
        unmapped: &checked.unmapped,
    };
    let mut text = match serde_json::to_string_pretty(&document) {
        Ok(text) => text,
        Err(error) => unreachable!("status structs hold only strings and integers: {error}"),
    };
    text.push('\n');
    text
}

/// The `rosetta status` text: procedures, orphans,
/// unanchored procedures, problems, unmapped directories, then a summary line.
pub fn status_human(checked: &Checked) -> String {
    let mut text = String::new();
    write_procedures(&mut text, checked, true);
    write_findings(&mut text, checked);
    write_unmapped(&mut text, checked);
    let report = &checked.report;
    push_line(
        &mut text,
        format!(
            "summary: {} fresh, {} stale, {} broken",
            report.count(Status::Fresh),
            report.count(Status::Stale),
            report.count(Status::Broken)
        ),
    );
    text
}

/// Procedure lines, each followed by its non-FRESH sources. FRESH procedures are
/// skipped unless `include_fresh`.
pub(super) fn write_procedures(text: &mut String, checked: &Checked, include_fresh: bool) {
    for procedure in &checked.report.procedures {
        if procedure.status == Status::Fresh && !include_fresh {
            continue;
        }
        write_procedure(text, procedure);
    }
}

pub(super) fn write_procedure(text: &mut String, procedure: &crate::anchor::ProcedureCheck) {
    push_line(
        text,
        format!("{:<6}  {}", procedure.status.text(), procedure.id),
    );
    for source in &procedure.sources {
        let why = match &source.status {
            SourceStatus::Fresh => continue,
            SourceStatus::Stale { .. } => "changed".to_string(),
            SourceStatus::Broken(reason) => reason.to_string(),
        };
        push_line(
            text,
            format!(
                "        {}:{}-{}  {}",
                source.source.path,
                source.source.span.start_line(),
                source.source.span.end_line(),
                why
            ),
        );
    }
}

/// Orphan, unanchored, and problem lines.
pub(super) fn write_findings(text: &mut String, checked: &Checked) {
    for id in &checked.report.orphans {
        push_line(text, format!("orphan      {id}"));
    }
    for id in &checked.report.unanchored {
        push_line(text, format!("unanchored  {id}"));
    }
    for problem in &checked.problems {
        push_line(text, format_problem_line(problem));
    }
}

pub(super) fn write_unmapped(text: &mut String, checked: &Checked) {
    for directory in &checked.unmapped {
        push_line(text, format!("unmapped    {directory}"));
    }
}

pub(super) fn format_problem_line(problem: &crate::map::Problem) -> String {
    let place = if problem.line == 0 {
        problem.file.clone()
    } else {
        format!("{}:{}", problem.file, problem.line)
    };
    format!("problem     {place}: {}", problem.message)
}

fn push_line(text: &mut String, line: String) {
    text.push_str(&line);
    text.push('\n');
}
