use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::anchor;
use crate::map::{self, Area, Kind, LoadError, Map, Problem, Procedure};

/// The checked state of `.rosetta/`: the map, the anchor report, every problem, and
/// unmapped directories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub map: Map,
    pub anchors: anchor::Anchors,
    pub report: anchor::Report,
    /// Map, anchors, ignore-rule, and walk problems, sorted by file, then line (stable).
    pub problems: Vec<Problem>,
    pub unmapped: Vec<String>,
}

/// Loads the map, reads and checks the anchors, and finds unmapped directories.
/// Fails only when `map::load` fails.
pub fn check(repo_root: &Path) -> Result<Checked, LoadError> {
    let map = map::load(repo_root)?;
    let (anchors, anchor_problems) = anchor::read_anchors(repo_root);
    let report = anchor::check(repo_root, &anchors, &map.procedure_ids());
    let (unmapped, walk_problems) = anchor::find_unmapped(repo_root, &anchors);
    let overlap_problems = overlapping_anchor_problems(&map, &anchors);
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
    problems.extend(overlap_problems);
    problems.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    Ok(Checked {
        map,
        anchors,
        report,
        problems,
        unmapped,
    })
}

fn collect_code_procedures<'a>(areas: &'a [Area], out: &mut BTreeMap<&'a str, &'a Procedure>) {
    for area in areas {
        for procedure in &area.procedures {
            if matches!(procedure.kind, Kind::Entry | Kind::Operation) {
                out.insert(&procedure.id, procedure);
            }
        }
        collect_code_procedures(&area.areas, out);
    }
}

fn overlapping_anchor_problems(map: &Map, anchors: &anchor::Anchors) -> Vec<Problem> {
    let mut by_id = BTreeMap::new();
    collect_code_procedures(&map.areas, &mut by_id);
    let pages: Vec<&Procedure> = by_id.into_values().collect();
    let mut problems = Vec::new();
    for (i, &first) in pages.iter().enumerate() {
        let Some(first_sources) = anchors.procedures.get(&first.id) else {
            continue;
        };
        for &second in &pages[i + 1..] {
            let Some(second_sources) = anchors.procedures.get(&second.id) else {
                continue;
            };
            let mut seen_paths = BTreeSet::new();
            for s1 in first_sources {
                if seen_paths.contains(s1.path.as_str()) {
                    continue;
                }
                for s2 in second_sources {
                    if s1.path != s2.path {
                        continue;
                    }
                    let start = s1.span.start_line().max(s2.span.start_line());
                    let end = s1.span.end_line().min(s2.span.end_line());
                    if start <= end {
                        seen_paths.insert(s1.path.as_str());
                        problems.push(Problem {
                            file: second.file.clone(),
                            line: second.line,
                            message: format!(
                                "this page anchors lines {start}-{end} of {}, which \"{}\" anchors too; map a piece of code with one page",
                                s1.path, first.id
                            ),
                        });
                        break;
                    }
                }
            }
        }
    }
    problems
}
