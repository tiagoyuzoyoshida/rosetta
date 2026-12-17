use std::collections::BTreeSet;

use super::model::Problem;

pub const SWARM_PATH: &str = ".rosetta/swarm.md";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwarmSection {
    pub area: String,
    pub line: usize,
    pub paths: Vec<String>,
}

/// Parses `.rosetta/swarm.md`. Never fails: malformed lines become `Problem`s with
/// `file` set to `SWARM_PATH`.
pub fn parse_swarm(text: &str) -> (Vec<SwarmSection>, Vec<Problem>) {
    let mut sections: Vec<SwarmSection> = Vec::new();
    let mut problems = Vec::new();
    let mut seen_areas = BTreeSet::new();
    let mut saw_title = false;
    let mut in_section = false;
    let mut in_duplicate = false;

    for (index, raw_line) in text.lines().enumerate() {
        let line_no = index + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !saw_title {
            saw_title = true;
            if trimmed != "# Swarm" {
                problems.push(problem(line_no, "expected \"# Swarm\" first"));
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("## ") {
            let area = rest.trim().to_string();
            in_section = true;
            if seen_areas.insert(area.clone()) {
                in_duplicate = false;
                sections.push(SwarmSection {
                    area,
                    line: line_no,
                    paths: Vec::new(),
                });
            } else {
                in_duplicate = true;
                problems.push(problem(
                    line_no,
                    format!("area \"{area}\" has two sections"),
                ));
            }
            continue;
        }
        if in_section {
            if let Some(rest) = trimmed.strip_prefix("- ") {
                let path = rest.trim();
                if !path.is_empty() {
                    if !in_duplicate {
                        if let Some(section) = sections.last_mut() {
                            section.paths.push(path.to_string());
                        }
                    }
                    continue;
                }
            }
        }
        problems.push(problem(line_no, "expected \"- <path>\" in a swarm section"));
    }

    if !saw_title {
        problems.push(problem(0, "expected \"# Swarm\" first"));
    }

    (sections, problems)
}

fn problem(line: usize, message: impl Into<String>) -> Problem {
    Problem {
        file: SWARM_PATH.to_string(),
        line,
        message: message.into(),
    }
}
