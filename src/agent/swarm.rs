use std::fmt::Write as _;
use std::path::Path;

use super::check::Checked;
use crate::anchor::code_files;
use crate::swarm::{plan_problems, worker_prompt};

/// Checks the skeleton and `.rosetta/swarm.md`. Returns worker prompts and `true`
/// when ready, or problem lines and `false` otherwise.
pub fn swarm(repo_root: &Path, checked: &Checked) -> (String, bool) {
    let (files, _) = code_files(repo_root);
    let problems = plan_problems(&checked.map, &checked.report, &checked.problems, &files);
    let mut out = String::new();
    if problems.is_empty() {
        if let Some(sections) = checked.map.swarm.as_deref() {
            for section in sections {
                let _ = writeln!(out, "{}", worker_prompt(&section.area));
            }
        }
        (out, true)
    } else {
        for problem in &problems {
            let _ = writeln!(out, "{problem}");
        }
        let noun = if problems.len() == 1 {
            "problem"
        } else {
            "problems"
        };
        let _ = writeln!(
            out,
            "swarm: the plan is not ready ({} {noun})",
            problems.len()
        );
        (out, false)
    }
}
