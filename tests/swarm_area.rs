use std::fs;
use std::path::Path;

use rosetta::agent::{check, verify_area};
use rosetta::anchor::{hash_span, LineSpan, Status};
use rosetta::swarm::{area_failures, AreaFailure};
use tempfile::TempDir;

fn write(dir: &Path, relative: &str, content: &str) {
    let path = dir.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn source_json(dir: &Path, path: &str, start: usize, end: usize) -> String {
    let sha256 = hash_span(dir, path, LineSpan::new(start, end).unwrap()).unwrap();
    format!(r#"{{"path":"{path}","start_line":{start},"end_line":{end},"sha256":"{sha256}"}}"#)
}

#[test]
fn area_passes_when_other_area_has_problems_and_links_to_unwritten_pages() {
    let dir = TempDir::new().unwrap();
    write(
        dir.path(),
        ".rosetta/system.md",
        "# Sys\n\nAlpha and Beta.\n",
    );
    write(
        dir.path(),
        ".rosetta/areas/alpha.md",
        "# Alpha\n\nRuns Start.\n\n## Start\n\nWhen started, call [helper](beta/helper).\n\n1. [Helper](beta/helper).\n",
    );
    write(
        dir.path(),
        ".rosetta/areas/beta.md",
        "# Beta\n\nNot written yet.\n",
    );
    write(dir.path(), "src/alpha.rs", "fn a() {}\n");
    let src = source_json(dir.path(), "src/alpha.rs", 1, 1);
    write(
        dir.path(),
        ".rosetta/anchors.json",
        &format!(r#"{{"version":5,"procedures":{{"alpha/start":{{"sources":[{src}]}}}}}}"#),
    );

    let checked = check(dir.path()).unwrap();
    let failures = area_failures(
        &checked.map,
        &checked.report,
        &checked.problems,
        &checked.unmapped,
        &checked.anchors,
        "alpha",
    )
    .unwrap();
    assert!(failures.is_empty(), "{failures:?}");
    let verdict = verify_area(&checked, &checked.anchors, "alpha").unwrap();
    assert!(verdict.passed);
    assert_eq!(verdict.report, "verify: ok\n");
}

#[test]
fn area_fails_on_unanchored_data_page_and_stale_page() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), ".rosetta/system.md", "# Sys\n\nAlpha.\n");
    write(
        dir.path(),
        ".rosetta/areas/alpha.md",
        "# Alpha\n\nRuns Start.\n\n## Start\n\nWhen started, use [item](data/item).\n\n1. Read [item](data/item).\n",
    );
    write(
        dir.path(),
        ".rosetta/data/alpha.md",
        "# Alpha data\n\n## Item\n\nOne item.\n",
    );
    write(dir.path(), "src/alpha.rs", "fn a() {}\n");
    let src = source_json(dir.path(), "src/alpha.rs", 1, 1);
    write(dir.path(), "src/alpha.rs", "fn a_changed() {}\n");
    write(
        dir.path(),
        ".rosetta/anchors.json",
        &format!(r#"{{"version":5,"procedures":{{"alpha/start":{{"sources":[{src}]}}}}}}"#),
    );

    let checked = check(dir.path()).unwrap();
    let failures = area_failures(
        &checked.map,
        &checked.report,
        &checked.problems,
        &checked.unmapped,
        &checked.anchors,
        "alpha",
    )
    .unwrap();
    assert_eq!(
        failures,
        vec![
            AreaFailure::Page {
                id: "alpha/start".to_string(),
                status: Some(Status::Stale),
            },
            AreaFailure::Page {
                id: "data/item".to_string(),
                status: None,
            },
        ]
    );
    let verdict = verify_area(&checked, &checked.anchors, "alpha").unwrap();
    assert!(!verdict.passed);
    assert!(verdict.report.contains("STALE   alpha/start"));
    assert!(verdict.report.contains("data/item is not anchored"));
    assert!(verdict.report.contains("verify: failed (2 issues)"));
}

#[test]
fn area_fails_on_unmapped_directory_and_unanchored_file_in_swarm_md() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), ".rosetta/system.md", "# Sys\n\nAlpha.\n");
    write(
        dir.path(),
        ".rosetta/areas/alpha.md",
        "# Alpha\n\nRuns Start.\n\n## Start\n\nWhen started, run.\n\n1. Run.\n",
    );
    write(
        dir.path(),
        ".rosetta/swarm.md",
        "# Swarm\n\n## alpha\n\n- src/alpha/\n- src/entry.rs\n",
    );
    write(dir.path(), "src/alpha/a.rs", "fn a() {}\n");
    write(dir.path(), "src/alpha/unmapped/b.rs", "fn b() {}\n");
    write(dir.path(), "src/entry.rs", "fn main() {}\n");
    let src = source_json(dir.path(), "src/alpha/a.rs", 1, 1);
    write(
        dir.path(),
        ".rosetta/anchors.json",
        &format!(r#"{{"version":5,"procedures":{{"alpha/start":{{"sources":[{src}]}}}}}}"#),
    );

    let checked = check(dir.path()).unwrap();
    let failures = area_failures(
        &checked.map,
        &checked.report,
        &checked.problems,
        &checked.unmapped,
        &checked.anchors,
        "alpha",
    )
    .unwrap();
    assert_eq!(
        failures,
        vec![
            AreaFailure::Directory("src/alpha/unmapped/".to_string()),
            AreaFailure::File("src/entry.rs".to_string()),
        ]
    );
    let verdict = verify_area(&checked, &checked.anchors, "alpha").unwrap();
    assert!(!verdict.passed);
    assert!(verdict
        .report
        .contains("src/alpha/unmapped/ holds code with no anchored page"));
    assert!(verdict.report.contains("src/entry.rs has no anchored page"));
}

#[test]
fn unknown_area_returns_none_and_error() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), ".rosetta/system.md", "# Sys\n\n");
    write(
        dir.path(),
        ".rosetta/anchors.json",
        r#"{"version":5,"procedures":{}}"#,
    );
    let checked = check(dir.path()).unwrap();
    assert!(area_failures(
        &checked.map,
        &checked.report,
        &checked.problems,
        &checked.unmapped,
        &checked.anchors,
        "missing"
    )
    .is_none());
    assert_eq!(
        verify_area(&checked, &checked.anchors, "missing"),
        Err("unknown area \"missing\"".to_string())
    );
}
