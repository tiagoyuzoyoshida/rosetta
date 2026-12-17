use super::check::Checked;
use super::status::{
    format_problem_line, write_findings, write_procedure, write_procedures, write_unmapped,
};
use crate::anchor::{Anchors, Status};
use crate::swarm::{area_failures, AreaFailure};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub report: String,
    pub passed: bool,
    pub issues: usize,
}

/// I9: passes when every procedure is FRESH and there are no problems, orphans,
/// unanchored procedures, or unmapped directories. The report lists only what fails.
pub fn verify(checked: &Checked) -> Verdict {
    let report = &checked.report;
    let issues = report.procedures.len() - report.count(Status::Fresh)
        + report.orphans.len()
        + report.unanchored.len()
        + checked.problems.len()
        + checked.unmapped.len();
    let mut text = String::new();
    write_procedures(&mut text, checked, false);
    write_findings(&mut text, checked);
    write_unmapped(&mut text, checked);
    finish_verdict(text, issues)
}

/// Checks one worker's area (6.9). Returns `Err` when `area` is not in the map.
pub fn verify_area(checked: &Checked, anchors: &Anchors, area: &str) -> Result<Verdict, String> {
    let failures = area_failures(
        &checked.map,
        &checked.report,
        &checked.problems,
        &checked.unmapped,
        anchors,
        area,
    )
    .ok_or_else(|| format!("unknown area \"{area}\""))?;
    let mut text = String::new();
    for failure in &failures {
        match failure {
            AreaFailure::Problem(problem) => {
                text.push_str(&format_problem_line(problem));
                text.push('\n');
            }
            AreaFailure::Page {
                id,
                status: Some(status),
            } => {
                if let Some(proc_check) = checked.report.procedures.iter().find(|pc| &pc.id == id) {
                    write_procedure(&mut text, proc_check);
                } else {
                    text.push_str(&format!("{:<6}  {id}\n", status.text()));
                }
            }
            AreaFailure::Page { id, status: None } => {
                text.push_str(&format!("{id} is not anchored\n"));
            }
            AreaFailure::Directory(dir) => {
                text.push_str(&format!("{dir} holds code with no anchored page\n"));
            }
            AreaFailure::File(file) => {
                text.push_str(&format!("{file} has no anchored page\n"));
            }
        }
    }
    Ok(finish_verdict(text, failures.len()))
}

fn finish_verdict(mut text: String, issues: usize) -> Verdict {
    let passed = issues == 0;
    if passed {
        text.push_str("verify: ok\n");
    } else {
        let noun = if issues == 1 { "issue" } else { "issues" };
        text.push_str(&format!("verify: failed ({issues} {noun})\n"));
        text.push_str("Run rosetta spec to see how to fix the map.\n");
    }
    Verdict {
        report: text,
        passed,
        issues,
    }
}
