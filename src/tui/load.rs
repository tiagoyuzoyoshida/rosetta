use std::path::Path;
use std::time::{Duration, SystemTime};

use crate::anchor;
use crate::map::{self, Map, Problem};

const SURVEY_MAX_AGE: Duration = Duration::from_secs(30 * 60);

/// What the TUI shows: the map, its anchor report, and the notes for the system node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub map: Map,
    pub anchors: anchor::Anchors,
    pub report: anchor::Report,
    /// Map, anchors, ignore-rule, and walk problems together.
    pub problem_count: usize,
    pub problems: Vec<Problem>,
    pub unmapped: Vec<String>,
    pub coverage: anchor::Coverage,
    pub survey: Option<(SystemTime, u64)>,
}

impl Snapshot {
    /// Number of issues `rosetta verify` would report.
    pub fn issues(&self) -> usize {
        self.report.procedures.len() - self.report.count(anchor::Status::Fresh)
            + self.report.orphans.len()
            + self.report.unanchored.len()
            + self.problem_count
            + self.unmapped.len()
    }

    /// True when `rosetta verify` would pass: every procedure is fresh and there
    /// are no problems, orphans, unanchored procedures, or unmapped directories.
    pub fn passes(&self) -> bool {
        self.issues() == 0
    }

    /// True when the waiting screen should show that the agent is studying the code.
    pub fn is_studying(&self) -> bool {
        self.map.is_waiting()
            && self.map.areas.is_empty()
            && self.map.data.is_empty()
            && self.survey.is_some()
    }
}

/// Loads `.rosetta/` as `agent::check` does. Fails only when `map::load` fails.
pub fn load(repo_root: &Path) -> Result<Snapshot, map::LoadError> {
    let map = map::load(repo_root)?;
    let (anchors, anchor_problems) = anchor::read_anchors(repo_root);
    let report = anchor::check(repo_root, &anchors, &map.procedure_ids());
    let (unmapped, coverage, walk_problems) = anchor::inspect(repo_root, &anchors);
    let mut problems = map.problems.clone();
    problems.extend(
        anchor_problems
            .into_iter()
            .chain(walk_problems)
            .map(|problem| Problem {
                file: problem.file,
                line: problem.line,
                message: problem.message,
            }),
    );
    let problem_count = problems.len();
    let survey = crate::swarm::survey_marker(repo_root, &std::env::temp_dir())
        .and_then(|path| crate::swarm::read_survey_marker(&path))
        .filter(|(modified, _)| {
            SystemTime::now()
                .duration_since(*modified)
                .ok()
                .is_some_and(|age| age <= SURVEY_MAX_AGE)
        });
    Ok(Snapshot {
        map,
        anchors,
        report,
        problem_count,
        problems,
        unmapped,
        coverage,
        survey,
    })
}

/// Newest modification time of the files under `.rosetta/`, skipping unreadable entries.
pub fn last_write(repo_root: &Path) -> Option<SystemTime> {
    newest_modified(&repo_root.join(".rosetta"))
}

fn newest_modified(dir: &Path) -> Option<SystemTime> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut newest: Option<SystemTime> = None;
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let candidate = if file_type.is_dir() {
            newest_modified(&entry.path())
        } else if file_type.is_file() {
            entry.metadata().and_then(|m| m.modified()).ok()
        } else {
            None
        };
        if let Some(time) = candidate {
            newest = Some(newest.map_or(time, |prev| prev.max(time)));
        }
    }
    newest
}
