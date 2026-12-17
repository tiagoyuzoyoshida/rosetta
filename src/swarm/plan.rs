use std::collections::BTreeMap;

use super::area::find_area;
use crate::anchor::{CodeFile, Report, Status};
use crate::map::load::SWARM_DELETE_HINT;
use crate::map::{Kind, Map, Problem, SWARM_PATH};

/// Returns the prompt sent to one worker for `area`.
pub fn worker_prompt(area: &str) -> String {
    format!(
        "Run the command `rosetta spec` and follow its section \"Mapping one area\" to map the area {area}."
    )
}

/// Checks the skeleton map and `.rosetta/swarm.md` before launching workers (6.9).
pub fn plan_problems(
    map: &Map,
    report: &Report,
    problems: &[Problem],
    code_files: &[CodeFile],
) -> Vec<String> {
    let Some(sections) = map.swarm.as_deref() else {
        return vec![
            ".rosetta/swarm.md does not exist; write the plan first (rosetta spec, section \"Mapping a repository\")".to_string(),
        ];
    };

    let mut out = Vec::new();

    for problem in problems {
        if problem.file == SWARM_PATH && problem.message != SWARM_DELETE_HINT {
            out.push(format!(
                "{}:{}: {}",
                problem.file, problem.line, problem.message
            ));
        }
    }

    for section in sections {
        match find_area(&map.areas, &section.area) {
            None => out.push(format!(
                "swarm.md:{}: no area \"{}\" in the map",
                section.line, section.area
            )),
            Some(area) => {
                if !area.procedures.iter().any(|proc| proc.kind == Kind::Entry) {
                    out.push(format!(
                        "swarm.md:{}: area \"{}\" has no entry point",
                        section.line, section.area
                    ));
                }
            }
        }
    }

    let mut uncovered: BTreeMap<String, u64> = BTreeMap::new();
    let mut double_covered = Vec::new();
    for file in code_files {
        let matching: Vec<&str> = sections
            .iter()
            .filter(|section| {
                section
                    .paths
                    .iter()
                    .any(|pattern| path_covers(pattern, &file.path))
            })
            .map(|section| section.area.as_str())
            .collect();
        if matching.is_empty() {
            let dir = match file.path.rsplit_once('/') {
                Some((parent, _)) => format!("{parent}/"),
                None => "./".to_string(),
            };
            *uncovered.entry(dir).or_insert(0) += 1;
        } else if matching.len() >= 2 {
            double_covered.push(format!(
                "{} is mapped by two workers: {}",
                file.path,
                matching.join(", ")
            ));
        }
    }
    for (dir, count) in uncovered {
        let noun = if count == 1 { "file" } else { "files" };
        out.push(format!(
            "{dir} has code no worker maps: {} {noun}",
            format_thousands(count)
        ));
    }
    out.extend(double_covered);

    for id in map.procedure_ids() {
        match report.procedures.iter().find(|proc| proc.id == id) {
            None => out.push(format!("{id} is not anchored")),
            Some(proc) if proc.status != Status::Fresh => {
                out.push(format!("{id} is {}", proc.status.text()));
            }
            Some(_) => {}
        }
    }

    for problem in problems {
        if problem.file == SWARM_PATH || is_skeleton_allowed(&problem.message) {
            continue;
        }
        out.push(format!(
            "{}:{}: {}",
            problem.file, problem.line, problem.message
        ));
    }

    out
}

fn path_covers(pattern: &str, file_path: &str) -> bool {
    if pattern.ends_with('/') {
        file_path.starts_with(pattern)
    } else {
        file_path == pattern
    }
}

fn is_skeleton_allowed(message: &str) -> bool {
    (message.starts_with("entry point \"") && message.ends_with("has no steps"))
        || (message.starts_with("operation \"")
            && message.ends_with("is not reachable from any entry point"))
        || (message.starts_with("data \"")
            && message.ends_with("is not linked from any reachable entry point or operation"))
}

fn format_thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (digits.len() - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}
