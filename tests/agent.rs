use std::fs;
use std::path::Path;

use rosetta::agent::{check, parse_lines, status_human, status_json, survey, swarm, verify};
use rosetta::anchor::{hash_span, LineSpan};
use rosetta::map::{LoadError, Problem};
use tempfile::TempDir;

const OPS: &str = "# Ops\n\nOps holds the Fresh op, which leads to the Stale op, the Broken op, and the Unanchored op.\n\n## Fresh op\n\nWhen started, run.\n\n1. [Check the stale one](ops/stale-op).\n2. [Repair the broken one](ops/broken-op).\n3. [Finish](ops/unanchored-op).\n\n## Stale op\n\nSummary.\n\n## Broken op\n\nSummary.\n\n## Unanchored op\n\nSummary uses [item](data/item).\n";
const DATA: &str = "# Items\n\n## Item\n\nOne item.\n";
const ONLY_FRESH_OP: &str =
    "# Ops\n\nOps holds the Fresh op.\n\n## Fresh op\n\nWhen started, run.\n\n1. Do it.\n";
const SYSTEM: &str = "# Shop\n\nSells things. Open Ops first.\n";

fn write(dir: &Path, relative: &str, content: &str) {
    let path = dir.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn span(start_line: usize, end_line: usize) -> LineSpan {
    LineSpan::new(start_line, end_line).unwrap()
}

fn hash(dir: &Path, path: &str) -> String {
    hash_span(dir, path, span(1, 2)).unwrap()
}

fn source_json(path: &str, start_line: usize, sha256: &str) -> String {
    format!(r#"{{"path":"{path}","start_line":{start_line},"end_line":2,"sha256":"{sha256}"}}"#)
}

/// A map with one procedure, `ops/fresh-op`, anchored to a source that matches.
fn clean() -> TempDir {
    let dir = TempDir::new().unwrap();
    write(dir.path(), ".rosetta/system.md", SYSTEM);
    write(dir.path(), ".rosetta/areas/ops.md", ONLY_FRESH_OP);
    write(dir.path(), "src/fresh.rs", "a\nb\nc\n");
    let fresh = source_json("src/fresh.rs", 1, &hash(dir.path(), "src/fresh.rs"));
    write(
        dir.path(),
        ".rosetta/anchors.json",
        &format!(r#"{{"version":5,"procedures":{{"ops/fresh-op":{{"sources":[{fresh}]}}}}}}"#),
    );
    dir
}

/// One FRESH, one STALE, one BROKEN, an orphan, an unanchored procedure, an anchors
/// problem (line 0), a map problem (line 5), and the unmapped directory `extra/`.
fn full() -> TempDir {
    let dir = TempDir::new().unwrap();
    write(dir.path(), ".rosetta/system.md", SYSTEM);
    write(dir.path(), ".rosetta/areas/ops.md", OPS);
    write(dir.path(), ".rosetta/data/items.md", DATA);
    write(dir.path(), ".rosetta/areas/bad.md", "\n\n\n\ntext\n");
    write(dir.path(), "src/fresh.rs", "a\nb\nc\n");
    write(dir.path(), "src/stale.rs", "a\nb\nc\n");
    write(dir.path(), "extra/code.rs", "fn extra() {}\n");
    let fresh = source_json("src/fresh.rs", 1, &hash(dir.path(), "src/fresh.rs"));
    let zero_start = source_json("src/fresh.rs", 0, &hash(dir.path(), "src/fresh.rs"));
    let stale = source_json("src/stale.rs", 1, &hash(dir.path(), "src/stale.rs"));
    write(dir.path(), "src/stale.rs", "a\nchanged\nc\n");
    let broken = source_json("src/gone.rs", 1, &"0".repeat(64));
    let orphan = source_json("src/fresh.rs", 1, &"1".repeat(64));
    write(
        dir.path(),
        ".rosetta/anchors.json",
        &format!(
            r#"{{"version":5,"procedures":{{
                "ops/fresh-op":{{"sources":[{fresh},{zero_start}]}},
                "ops/stale-op":{{"sources":[{stale}]}},
                "ops/broken-op":{{"sources":[{broken}]}},
                "data/item":{{"sources":[{fresh}]}},
                "ops/old":{{"sources":[{orphan}]}}}}}}"#
        ),
    );
    dir
}

fn problem(file: &str, line: usize, message: &str) -> Problem {
    Problem {
        file: file.to_string(),
        line,
        message: message.to_string(),
    }
}

#[test]
fn check_merges_and_sorts_problems() {
    let checked = check(full().path()).unwrap();
    assert_eq!(checked.map.problems.len(), 1);
    assert_eq!(
        checked.problems,
        vec![
            problem(
                ".rosetta/anchors.json",
                0,
                "ops/fresh-op: start_line must be at least 1"
            ),
            checked.map.problems[0].clone(),
        ]
    );
    assert_eq!(checked.map.problems[0].file, ".rosetta/areas/bad.md");
    assert_eq!(checked.map.problems[0].line, 5);
    assert_eq!(checked.unmapped, vec!["extra/".to_string()]);
}

#[test]
fn check_fails_without_rosetta_dir() {
    let dir = TempDir::new().unwrap();
    assert!(matches!(check(dir.path()), Err(LoadError::NotInitialized)));
}

#[test]
fn status_human_exact_output() {
    let checked = check(full().path()).unwrap();
    let expected = "FRESH   data/item\n\
         BROKEN  ops/broken-op\n\
         \x20       src/gone.rs:1-2  file missing\n\
         FRESH   ops/fresh-op\n\
         STALE   ops/stale-op\n\
         \x20       src/stale.rs:1-2  changed\n\
         orphan      ops/old\n\
         unanchored  ops/unanchored-op\n\
         problem     .rosetta/anchors.json: ops/fresh-op: start_line must be at least 1\n\
         problem     .rosetta/areas/bad.md:5: expected \"# <name>\" first\n\
         unmapped    extra/\n\
         summary: 2 fresh, 1 stale, 1 broken\n";
    assert_eq!(status_human(&checked), expected);
}

#[test]
fn verify_passes_on_clean_map() {
    let verdict = verify(&check(clean().path()).unwrap());
    assert!(verdict.passed);
    assert_eq!(verdict.report, "verify: ok\n");
}

#[test]
fn verify_report_lists_only_failures() {
    let verdict = verify(&check(full().path()).unwrap());
    assert!(!verdict.passed);
    assert!(!verdict.report.contains("FRESH"));
    assert!(verdict.report.contains("BROKEN  ops/broken-op"));
    assert!(verdict.report.contains("STALE   ops/stale-op"));
    assert!(verdict.report.contains("orphan      ops/old"));
    assert!(verdict.report.contains("unmapped    extra/"));
    assert!(verdict.report.contains("verify: failed (7 issues)\n"));
    assert!(verdict
        .report
        .ends_with("Run rosetta spec to see how to fix the map.\n"));
}

#[test]
fn verify_fails_on_unanchored() {
    let dir = clean();
    write(dir.path(), ".rosetta/areas/ops.md", OPS);
    write(dir.path(), ".rosetta/data/items.md", DATA);
    let verdict = verify(&check(dir.path()).unwrap());
    assert!(!verdict.passed);
    assert!(verdict.report.contains("unanchored  ops/unanchored-op"));
}

#[test]
fn verify_fails_on_problem_only() {
    let dir = clean();
    write(dir.path(), ".rosetta/areas/bad.md", "text\n");
    let verdict = verify(&check(dir.path()).unwrap());
    assert!(!verdict.passed);
    assert!(verdict
        .report
        .contains("problem     .rosetta/areas/bad.md:1"));
    assert!(verdict.report.contains("verify: failed (1 issue)\n"));
    assert!(verdict
        .report
        .ends_with("Run rosetta spec to see how to fix the map.\n"));
}

#[test]
fn non_code_directory_is_not_unmapped_and_passes_verify() {
    let dir = clean();
    write(dir.path(), "docs/readme.txt", "x\n");
    let checked = check(dir.path()).unwrap();
    assert!(checked.unmapped.is_empty());
    assert!(verify(&checked).passed);
}

#[test]
fn unmapped_code_directory_fails_verify() {
    let dir = clean();
    write(dir.path(), "extra/code.rs", "fn extra() {}\n");
    let checked = check(dir.path()).unwrap();
    assert_eq!(checked.unmapped, vec!["extra/".to_string()]);
    let verdict = verify(&checked);
    assert!(!verdict.passed);
    assert!(verdict.report.contains("unmapped    extra/"));
    assert!(verdict.report.contains("verify: failed (1 issue)\n"));
}

#[test]
fn system_only_map_with_code_fails_verify_with_no_areas_and_unmapped() {
    let dir = TempDir::new().unwrap();
    write(
        dir.path(),
        ".rosetta/system.md",
        "# Shop\n\nSells things.\n",
    );
    write(
        dir.path(),
        ".rosetta/anchors.json",
        r#"{"version":5,"procedures":{}}"#,
    );
    write(dir.path(), "src/main.rs", "fn main() {}\n");
    let checked = check(dir.path()).unwrap();
    let verdict = verify(&checked);
    assert!(!verdict.passed);
    assert!(verdict.report.contains(
        "problem     .rosetta/system.md:1: the system has no areas; write an area for each part of the system"
    ));
    assert!(verdict.report.contains("unmapped    src/"));
    assert!(verdict.report.contains("verify: failed (2 issues)\n"));
}

#[test]
fn parse_lines_accepts_and_rejects() {
    assert_eq!(parse_lines("3:7"), Ok(span(3, 7)));
    for text in ["3", "3:", ":7", "a:b", "3:7:9", ""] {
        assert_eq!(
            parse_lines(text),
            Err("expected <start>:<end>, for example 12:40".to_string()),
            "{text}"
        );
    }
    assert_eq!(
        parse_lines("0:2"),
        Err("start_line must be at least 1".to_string())
    );
    assert_eq!(
        parse_lines("5:2"),
        Err("start_line 5 is after end_line 2".to_string())
    );
}

#[test]
fn status_json_is_version_5_with_kind_after_id() {
    let checked = check(full().path()).unwrap();
    let text = status_json(&checked);
    assert!(text.starts_with("{\n  \"version\": 5,\n  \"summary\""));
    assert!(text.contains("\"procedures\": ["));
    assert!(text.contains(
        "      \"id\": \"ops/fresh-op\",\n      \"kind\": \"entry\",\n      \"status\": \"FRESH\","
    ));
    assert!(text.contains(
        "      \"id\": \"data/item\",\n      \"kind\": \"data\",\n      \"status\": \"FRESH\","
    ));
    assert!(text.contains(
        "      \"id\": \"ops/stale-op\",\n      \"kind\": \"operation\",\n      \"status\": \"STALE\","
    ));
    assert!(text.ends_with("}\n"));
}

fn source_range(dir: &Path, path: &str, start_line: usize, end_line: usize) -> String {
    let sha256 = hash_span(dir, path, span(start_line, end_line)).unwrap();
    format!(
        r#"{{"path":"{path}","start_line":{start_line},"end_line":{end_line},"sha256":"{sha256}"}}"#
    )
}

#[test]
fn overlapping_operations_report_one_problem_on_later_id() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), ".rosetta/system.md", SYSTEM);
    write(
        dir.path(),
        ".rosetta/areas/ops.md",
        "# Ops\n\nOps holds Start.\n\n## Start\n\nWhen started, run.\n\n1. [Alpha](ops/alpha) and [Beta](ops/beta).\n\n## Alpha\n\nFirst op.\n\n## Beta\n\nSecond op.\n",
    );
    let src: String = (1..=35).map(|i| format!("line {i}\n")).collect();
    write(dir.path(), "src/code.rs", &src);
    let s_start = source_range(dir.path(), "src/code.rs", 1, 5);
    let s_alpha = source_range(dir.path(), "src/code.rs", 10, 22);
    let s_beta = source_range(dir.path(), "src/code.rs", 15, 30);
    write(
        dir.path(),
        ".rosetta/anchors.json",
        &format!(
            r#"{{"version":5,"procedures":{{"ops/start":{{"sources":[{s_start}]}},"ops/alpha":{{"sources":[{s_alpha}]}},"ops/beta":{{"sources":[{s_beta}]}}}}}}"#
        ),
    );
    let checked = check(dir.path()).unwrap();
    assert_eq!(
        checked.problems,
        vec![problem(
            ".rosetta/areas/ops.md",
            15,
            "this page anchors lines 15-22 of src/code.rs, which \"ops/alpha\" anchors too; map a piece of code with one page"
        )]
    );
    assert!(!verify(&checked).passed);
}

#[test]
fn touching_spans_do_not_overlap() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), ".rosetta/system.md", SYSTEM);
    write(
        dir.path(),
        ".rosetta/areas/ops.md",
        "# Ops\n\nOps holds Start.\n\n## Start\n\nWhen started, run.\n\n1. [Alpha](ops/alpha) and [Beta](ops/beta).\n\n## Alpha\n\nFirst op.\n\n## Beta\n\nSecond op.\n",
    );
    let src: String = (1..=35).map(|i| format!("line {i}\n")).collect();
    write(dir.path(), "src/code.rs", &src);
    let s_start = source_range(dir.path(), "src/code.rs", 1, 5);
    let s_alpha = source_range(dir.path(), "src/code.rs", 10, 20);
    let s_beta = source_range(dir.path(), "src/code.rs", 21, 30);
    write(
        dir.path(),
        ".rosetta/anchors.json",
        &format!(
            r#"{{"version":5,"procedures":{{"ops/start":{{"sources":[{s_start}]}},"ops/alpha":{{"sources":[{s_alpha}]}},"ops/beta":{{"sources":[{s_beta}]}}}}}}"#
        ),
    );
    let checked = check(dir.path()).unwrap();
    assert_eq!(checked.problems, vec![]);
    assert!(verify(&checked).passed);
}

#[test]
fn data_page_overlapping_operation_is_not_a_problem() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), ".rosetta/system.md", SYSTEM);
    write(
        dir.path(),
        ".rosetta/areas/ops.md",
        "# Ops\n\nOps holds Start.\n\n## Start\n\nWhen started, run.\n\n1. Use [item](data/item).\n",
    );
    write(dir.path(), ".rosetta/data/items.md", DATA);
    write(dir.path(), "src/code.rs", "a\nb\nc\n");
    let s = source_range(dir.path(), "src/code.rs", 1, 3);
    write(
        dir.path(),
        ".rosetta/anchors.json",
        &format!(
            r#"{{"version":5,"procedures":{{"ops/start":{{"sources":[{s}]}},"data/item":{{"sources":[{s}]}}}}}}"#
        ),
    );
    let checked = check(dir.path()).unwrap();
    assert_eq!(checked.problems, vec![]);
}

#[test]
fn two_data_pages_overlapping_is_not_a_problem() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), ".rosetta/system.md", SYSTEM);
    write(
        dir.path(),
        ".rosetta/areas/ops.md",
        "# Ops\n\nOps holds Start.\n\n## Start\n\nWhen started, run.\n\n1. Use [one](data/one) and [two](data/two).\n",
    );
    write(
        dir.path(),
        ".rosetta/data/items.md",
        "# Items\n\n## One\n\nFirst.\n\n## Two\n\nSecond.\n",
    );
    write(dir.path(), "src/code.rs", "a\nb\nc\n");
    let s_start = source_range(dir.path(), "src/code.rs", 1, 1);
    let s_data = source_range(dir.path(), "src/code.rs", 2, 3);
    write(
        dir.path(),
        ".rosetta/anchors.json",
        &format!(
            r#"{{"version":5,"procedures":{{"ops/start":{{"sources":[{s_start}]}},"data/one":{{"sources":[{s_data}]}},"data/two":{{"sources":[{s_data}]}}}}}}"#
        ),
    );
    let checked = check(dir.path()).unwrap();
    assert_eq!(checked.problems, vec![]);
}

#[test]
fn survey_prints_languages_manifests_readme_directories_and_plan() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "Cargo.toml", "[package]\nname = \"x\"\n");
    write(dir.path(), "Makefile", "all:\n");
    write(dir.path(), "readme.md", "# Hi\n");
    write(dir.path(), "README.txt", "# Second\n");
    write(dir.path(), "src/a.rs", &"a\n".repeat(90));
    write(dir.path(), "src/sub/b.rs", &"b\n".repeat(5));
    write(dir.path(), "scripts/run.sh", &"s\n".repeat(5));
    write(dir.path(), "target/ignored.rs", &"t\n".repeat(500));

    let out = survey(dir.path());
    assert_eq!(
        out,
        "\
Code: 100 lines in 3 files, outside .rosettaignore.
Languages: Rust 95%, Shell 5%
Manifests: Cargo.toml, Makefile
README: README.txt

Directories:
  scripts/     5
  src/        95
    src/sub/   5

Plan: map it yourself, following the same phases.
"
    );
}

#[test]
fn survey_plan_boundaries() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "src/a.rs", &"a\n".repeat(3_999));
    assert_eq!(
        survey(dir.path()).lines().last(),
        Some("Plan: map it yourself, following the same phases.")
    );

    write(dir.path(), "src/a.rs", &"a\n".repeat(4_000));
    assert_eq!(
        survey(dir.path()).lines().last(),
        Some("Plan: map it with 2 workers.")
    );

    write(dir.path(), "src/a.rs", &"a\n".repeat(60_001));
    assert_eq!(
        survey(dir.path()).lines().last(),
        Some("Plan: map it with 8 workers. Send one read-only scout per top-level directory listed above before planning.")
    );
}

#[test]
fn survey_with_no_code() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "notes.txt", "hello\n");

    assert_eq!(
        survey(dir.path()),
        "\
Code: 0 lines in 0 files, outside .rosettaignore.
Manifests: none
README: none

Plan: map it yourself, following the same phases.
"
    );
}

#[test]
fn survey_uses_singular_for_one_line_and_one_file() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "src/main.rs", "fn main() {}\n");

    let report = survey(dir.path());
    assert!(
        report.starts_with("Code: 1 line in 1 file, outside .rosettaignore.\n"),
        "{report}"
    );
}

#[test]
fn survey_marker_is_stable_per_repo_and_reads_line_count() {
    let dir_a = TempDir::new().unwrap();
    let dir_b = TempDir::new().unwrap();
    let temp = TempDir::new().unwrap();

    let marker_a1 = rosetta::swarm::survey_marker(dir_a.path(), temp.path()).unwrap();
    let marker_a2 = rosetta::swarm::survey_marker(dir_a.path(), temp.path()).unwrap();
    let marker_b = rosetta::swarm::survey_marker(dir_b.path(), temp.path()).unwrap();

    assert_eq!(marker_a1, marker_a2);
    assert_ne!(marker_a1, marker_b);

    fs::write(&marker_a1, "42\n").unwrap();
    let (_modified, lines) = rosetta::swarm::read_survey_marker(&marker_a1).unwrap();
    assert_eq!(lines, 42);
}

fn swarm_skeleton() -> TempDir {
    let dir = TempDir::new().unwrap();
    write(
        dir.path(),
        ".rosetta/system.md",
        "# Sys\n\nAlpha and Beta.\n",
    );
    write(
        dir.path(),
        ".rosetta/areas/alpha.md",
        "# Alpha\n\nAlpha runs Start alpha.\n\n## Start alpha\n\nWhen alpha starts, run.\n",
    );
    write(
        dir.path(),
        ".rosetta/areas/beta.md",
        "# Beta\n\nBeta runs Start beta.\n\n## Start beta\n\nWhen beta starts, run.\n",
    );
    write(
        dir.path(),
        ".rosetta/data/shared.md",
        "# Shared\n\n## Item\n\nShared item.\n",
    );
    write(
        dir.path(),
        ".rosetta/swarm.md",
        "# Swarm\n\n## alpha\n\n- src/alpha/\n\n## beta\n\n- src/beta.rs\n",
    );
    write(dir.path(), "src/alpha/a.rs", "fn a() {}\n");
    write(dir.path(), "src/beta.rs", "fn b() {}\n");
    let sa = source_range(dir.path(), "src/alpha/a.rs", 1, 1);
    let sb = source_range(dir.path(), "src/beta.rs", 1, 1);
    write(
        dir.path(),
        ".rosetta/anchors.json",
        &format!(
            r#"{{"version":5,"procedures":{{"alpha/start-alpha":{{"sources":[{sa}]}},"beta/start-beta":{{"sources":[{sb}]}},"data/item":{{"sources":[{sa}]}}}}}}"#
        ),
    );
    dir
}

#[test]
fn swarm_ready_skeleton_prints_worker_prompts() {
    let dir = swarm_skeleton();
    let checked = check(dir.path()).unwrap();
    let (out, ready) = swarm(dir.path(), &checked);
    assert!(ready, "{out}");
    assert_eq!(
        out,
        "\
Run the command `rosetta spec` and follow its section \"Mapping one area\" to map the area alpha.
Run the command `rosetta spec` and follow its section \"Mapping one area\" to map the area beta.
"
    );
}

#[test]
fn swarm_reports_each_problem_kind() {
    // Missing swarm.md
    let dir = swarm_skeleton();
    fs::remove_file(dir.path().join(".rosetta/swarm.md")).unwrap();
    let checked = check(dir.path()).unwrap();
    let (out, ready) = swarm(dir.path(), &checked);
    assert!(!ready);
    assert!(out.contains(".rosetta/swarm.md does not exist;"), "{out}");

    // Unknown area
    let dir = swarm_skeleton();
    write(
        dir.path(),
        ".rosetta/swarm.md",
        "# Swarm\n\n## alpha\n\n- src/alpha/\n\n## ghost\n\n- src/beta.rs\n",
    );
    let checked = check(dir.path()).unwrap();
    let (out, ready) = swarm(dir.path(), &checked);
    assert!(!ready);
    assert!(
        out.contains("swarm.md:7: no area \"ghost\" in the map"),
        "{out}"
    );

    // Area without entry point
    let dir = swarm_skeleton();
    write(
        dir.path(),
        ".rosetta/areas/beta.md",
        "# Beta\n\nBeta runs Helper.\n\n## Helper\n\nJust an operation.\n",
    );
    let sa = source_range(dir.path(), "src/alpha/a.rs", 1, 1);
    let sb = source_range(dir.path(), "src/beta.rs", 1, 1);
    write(
        dir.path(),
        ".rosetta/anchors.json",
        &format!(
            r#"{{"version":5,"procedures":{{"alpha/start-alpha":{{"sources":[{sa}]}},"beta/helper":{{"sources":[{sb}]}},"data/item":{{"sources":[{sa}]}}}}}}"#
        ),
    );
    let checked = check(dir.path()).unwrap();
    let (out, ready) = swarm(dir.path(), &checked);
    assert!(!ready);
    assert!(
        out.contains("swarm.md:7: area \"beta\" has no entry point"),
        "{out}"
    );

    // Uncovered directory
    let dir = swarm_skeleton();
    write(dir.path(), "extra/c.rs", "fn c() {}\n");
    let checked = check(dir.path()).unwrap();
    let (out, ready) = swarm(dir.path(), &checked);
    assert!(!ready);
    assert!(
        out.contains("extra/ has code no worker maps: 1 file"),
        "{out}"
    );

    // Double-covered file
    let dir = swarm_skeleton();
    write(
        dir.path(),
        ".rosetta/swarm.md",
        "# Swarm\n\n## alpha\n\n- src/alpha/\n- src/beta.rs\n\n## beta\n\n- src/beta.rs\n",
    );
    let checked = check(dir.path()).unwrap();
    let (out, ready) = swarm(dir.path(), &checked);
    assert!(!ready);
    assert!(
        out.contains("src/beta.rs is mapped by two workers: alpha, beta"),
        "{out}"
    );

    // Unanchored page
    let dir = swarm_skeleton();
    let sa = source_range(dir.path(), "src/alpha/a.rs", 1, 1);
    let sb = source_range(dir.path(), "src/beta.rs", 1, 1);
    write(
        dir.path(),
        ".rosetta/anchors.json",
        &format!(
            r#"{{"version":5,"procedures":{{"alpha/start-alpha":{{"sources":[{sa}]}},"beta/start-beta":{{"sources":[{sb}]}}}}}}"#
        ),
    );
    let checked = check(dir.path()).unwrap();
    let (out, ready) = swarm(dir.path(), &checked);
    assert!(!ready);
    assert!(out.contains("data/item is not anchored"), "{out}");

    // Disallowed map problem (dangling link)
    let dir = swarm_skeleton();
    write(
        dir.path(),
        ".rosetta/areas/alpha.md",
        "# Alpha\n\nAlpha area.\n\n## Start alpha\n\nWhen alpha starts, use [missing](alpha/missing).\n",
    );
    let checked = check(dir.path()).unwrap();
    let (out, ready) = swarm(dir.path(), &checked);
    assert!(!ready);
    assert!(out.contains("link target \"alpha/missing\""), "{out}");
    assert!(out.contains("swarm: the plan is not ready ("), "{out}");
}
