use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use rosetta::anchor::{hash_span, LineSpan};
use serde_json::json;
use tempfile::TempDir;

const OPS: &str = "# Ops\n\nOps holds the Fresh op, which leads to the Stale op, the Broken op, and the Unanchored op.\n\n## Fresh op\n\nWhen started, run.\n\n1. [Check the stale one](ops/stale-op).\n2. [Repair the broken one](ops/broken-op).\n3. [Finish](ops/unanchored-op).\n\n## Stale op\n\nSummary.\n\n## Broken op\n\nSummary.\n\n## Unanchored op\n\nSummary.\n";
const ONLY_FRESH_OP: &str =
    "# Ops\n\nOps holds the Fresh op.\n\n## Fresh op\n\nWhen started, run.\n\n1. Do it.\n";
const SYSTEM: &str = "# Shop\n\nSells things. Open Ops first.\n";

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

#[test]
fn bare_rosetta_without_map_prints_prompt() {
    let dir = TempDir::new().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rosetta"))
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let out = stdout(&output);
    assert!(!out.contains("\x1b["), "{out}");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 19);
    assert_eq!(
        lines.first().copied(),
        Some("                   ⣀⣤⣶⣶⣿⣿⣿⣷⣶⣦⣤⣀")
    );
    assert_eq!(lines.last().copied(), Some(""));
    let version = format!("rosetta {}", env!("CARGO_PKG_VERSION"));
    assert!(out.contains(&version), "{out}");
    let words: Vec<&str> = out
        .split_whitespace()
        .filter(|word| !word.chars().all(|c| ('\u{2800}'..='\u{28FF}').contains(&c)))
        .collect();
    assert_eq!(
        words,
        [
            "rosetta",
            env!("CARGO_PKG_VERSION"),
            "No",
            ".rosetta/",
            "map",
            "here.",
            "Run",
            "rosetta",
            "init",
            "to",
            "start.",
            "It",
            "copies",
            "the",
            "prompt",
            "for",
            "your",
            "mapping",
            "agent",
            "and",
            "shows",
            "the",
            "map",
            "as",
            "the",
            "agent",
            "writes",
            "it.",
        ]
    );
    assert!(!out.contains("install-skill"), "{out}");
    assert_eq!(stderr(&output), "");
}

#[test]
fn version_prints_package_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_rosetta"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(stdout(&output).contains(env!("CARGO_PKG_VERSION")));
}

#[test]
fn install_skill_is_unknown_command() {
    let output = Command::new(env!("CARGO_BIN_EXE_rosetta"))
        .arg("install-skill")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn init_creates_layout_and_waits_for_system_description() {
    let dir = TempDir::new().unwrap();
    let init = run(dir.path(), &["init"]);
    assert_eq!(init.status.code(), Some(0));
    assert_eq!(
        stdout(&init),
        "initialized .rosetta/\n\nSend this to your mapping agent:\n  Run the command `rosetta spec` and follow its instructions to map this repository, launching subagents where it says to.\n"
    );
    let waiting_msg = "system.md is still the template from rosetta init; describe the system";
    let verify = run(dir.path(), &["verify"]);
    assert_eq!(verify.status.code(), Some(1));
    assert!(stdout(&verify).contains(waiting_msg), "{}", stdout(&verify));
    let status = run(dir.path(), &["status"]);
    assert_eq!(status.status.code(), Some(0));
    assert!(stdout(&status).contains(waiting_msg), "{}", stdout(&status));

    fs::write(
        dir.path().join(".rosetta/system.md"),
        "# Shop\n\nA small shop.\n",
    )
    .unwrap();
    let verify = run(dir.path(), &["verify"]);
    assert_eq!(verify.status.code(), Some(1), "{}", stdout(&verify));
    assert!(
        !stdout(&verify).contains(waiting_msg),
        "{}",
        stdout(&verify)
    );
    assert!(
        stdout(&verify)
            .contains("the system has no areas; write an area for each part of the system"),
        "{}",
        stdout(&verify)
    );
}

#[test]
fn init_fails_when_already_initialized() {
    let dir = TempDir::new().unwrap();
    fs::create_dir(dir.path().join(".rosetta")).unwrap();
    let output = run(dir.path(), &["init"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stderr(&output), "rosetta: .rosetta/ already exists\n");
}

#[test]
fn init_removes_survey_marker() {
    let dir = TempDir::new().unwrap();
    let tmp = TempDir::new().unwrap();
    fs::write(dir.path().join("lib.rs"), "pub fn f() {}\n").unwrap();

    let survey = Command::new(env!("CARGO_BIN_EXE_rosetta"))
        .current_dir(dir.path())
        .env("TMPDIR", tmp.path())
        .args(["survey"])
        .output()
        .unwrap();
    assert_eq!(survey.status.code(), Some(0));

    let marker = rosetta::swarm::survey_marker(dir.path(), tmp.path()).unwrap();
    assert!(marker.exists());

    let init = Command::new(env!("CARGO_BIN_EXE_rosetta"))
        .current_dir(dir.path())
        .env("TMPDIR", tmp.path())
        .args(["init"])
        .output()
        .unwrap();
    assert_eq!(init.status.code(), Some(0));
    assert!(!marker.exists());
}

#[test]
fn spec_prints_intro_skill_then_format() {
    let dir = TempDir::new().unwrap();
    let output = run(dir.path(), &["spec"]);
    assert_eq!(output.status.code(), Some(0));
    let out = stdout(&output);
    assert!(out.starts_with("You are a coding agent working with rosetta."));
    assert!(out.contains("# rosetta\n"));
    assert!(out.contains("# rosetta map format, version 5\n"));
    assert_eq!(out, rosetta::assets::spec_text());
}

fn write(dir: &Path, relative: &str, content: &str) {
    let path = dir.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn hash(dir: &Path, path: &str) -> String {
    hash_span(dir, path, LineSpan::new(1, 2).unwrap()).unwrap()
}

fn source_json(path: &str, start_line: usize, sha256: &str) -> String {
    format!(r#"{{"path":"{path}","start_line":{start_line},"end_line":2,"sha256":"{sha256}"}}"#)
}

fn write_anchors(dir: &Path, entries: &[(&str, &[String])]) {
    let procedures: Vec<String> = entries
        .iter()
        .map(|(id, sources)| format!(r#""{id}":{{"sources":[{}]}}"#, sources.join(",")))
        .collect();
    write(
        dir,
        ".rosetta/anchors.json",
        &format!(
            r#"{{"version":5,"procedures":{{{}}}}}"#,
            procedures.join(",")
        ),
    );
}

/// A map with one procedure, `ops/fresh-op`, anchored to a source that matches.
fn clean() -> TempDir {
    let dir = TempDir::new().unwrap();
    write(dir.path(), ".rosetta/system.md", SYSTEM);
    write(dir.path(), ".rosetta/areas/ops.md", ONLY_FRESH_OP);
    write(dir.path(), "src/fresh.rs", "a\nb\nc\n");
    let fresh = source_json("src/fresh.rs", 1, &hash(dir.path(), "src/fresh.rs"));
    write_anchors(dir.path(), &[("ops/fresh-op", &[fresh])]);
    dir
}

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rosetta"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

#[test]
fn status_json_matches_contract() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    write(root, ".rosetta/system.md", SYSTEM);
    write(root, ".rosetta/areas/ops.md", OPS);
    write(root, ".rosetta/areas/bad.md", "\n\n\n\ntext\n");
    write(root, "src/fresh.rs", "a\nb\nc\n");
    write(root, "src/stale.rs", "a\nb\nc\n");
    write(root, "extra/code.rs", "fn extra() {}\n");
    let fresh_sha = hash(root, "src/fresh.rs");
    let stale_sha = hash(root, "src/stale.rs");
    write(root, "src/stale.rs", "a\nchanged\nc\n");
    let actual_sha = hash(root, "src/stale.rs");
    let gone_sha = "0".repeat(64);
    let orphan_sha = "1".repeat(64);
    write_anchors(
        root,
        &[
            (
                "ops/fresh-op",
                &[
                    source_json("src/fresh.rs", 1, &fresh_sha),
                    source_json("src/fresh.rs", 0, &fresh_sha),
                ],
            ),
            (
                "ops/stale-op",
                &[source_json("src/stale.rs", 1, &stale_sha)],
            ),
            ("ops/broken-op", &[source_json("src/gone.rs", 1, &gone_sha)]),
            ("ops/old", &[source_json("src/fresh.rs", 1, &orphan_sha)]),
        ],
    );

    let output = run(root, &["status", "--json"]);

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stderr(&output), "");
    let actual: serde_json::Value = serde_json::from_str(&stdout(&output)).unwrap();
    let expected = json!({
        "version": 5,
        "summary": { "fresh": 1, "stale": 1, "broken": 1 },
        "procedures": [
            {
                "id": "ops/broken-op",
                "kind": "operation",
                "status": "BROKEN",
                "sources": [{
                    "path": "src/gone.rs", "start_line": 1, "end_line": 2,
                    "status": "BROKEN", "expected_sha256": gone_sha,
                    "reason": "file_missing", "detail": "file missing"
                }]
            },
            {
                "id": "ops/fresh-op",
                "kind": "entry",
                "status": "FRESH",
                "sources": [{
                    "path": "src/fresh.rs", "start_line": 1, "end_line": 2,
                    "status": "FRESH", "expected_sha256": fresh_sha
                }]
            },
            {
                "id": "ops/stale-op",
                "kind": "operation",
                "status": "STALE",
                "sources": [{
                    "path": "src/stale.rs", "start_line": 1, "end_line": 2,
                    "status": "STALE", "expected_sha256": stale_sha,
                    "actual_sha256": actual_sha
                }]
            }
        ],
        "orphans": ["ops/old"],
        "unanchored": ["ops/unanchored-op"],
        "problems": [
            {
                "file": ".rosetta/anchors.json", "line": 0,
                "message": "ops/fresh-op: start_line must be at least 1"
            },
            {
                "file": ".rosetta/areas/bad.md", "line": 5,
                "message": "expected \"# <name>\" first"
            }
        ],
        "unmapped": ["extra/"]
    });
    assert_eq!(actual, expected);
    assert!(stdout(&output).starts_with("{\n  \"version\": 5,\n  \"summary\""));
}

#[test]
fn status_human_exits_0() {
    let output = run(clean().path(), &["status"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stderr(&output), "");
    assert_eq!(
        stdout(&output),
        "FRESH   ops/fresh-op\nsummary: 1 fresh, 0 stale, 0 broken\n"
    );
}

#[test]
fn status_without_rosetta_dir_exits_2() {
    let dir = TempDir::new().unwrap();
    let output = run(dir.path(), &["status"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("no .rosetta/ directory"));
    assert_eq!(stdout(&output), "");
}

#[test]
fn verify_passes_when_all_fresh() {
    let output = run(clean().path(), &["verify"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stderr(&output), "");
    assert_eq!(stdout(&output), "verify: ok\n");
}

#[test]
fn verify_fails_on_stale() {
    let dir = clean();
    write(dir.path(), "src/fresh.rs", "a\nchanged\nc\n");
    let output = run(dir.path(), &["verify"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).contains("STALE   ops/fresh-op"));
}

#[test]
fn verify_fails_on_broken() {
    let dir = clean();
    fs::remove_file(dir.path().join("src/fresh.rs")).unwrap();
    let output = run(dir.path(), &["verify"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).contains("BROKEN  ops/fresh-op"));
    assert!(stdout(&output).contains("file missing"));
}

#[test]
fn verify_fails_on_orphan() {
    let dir = clean();
    let fresh = source_json("src/fresh.rs", 1, &hash(dir.path(), "src/fresh.rs"));
    let sources = [fresh];
    write_anchors(
        dir.path(),
        &[("ops/fresh-op", &sources), ("ops/old", &sources)],
    );
    let output = run(dir.path(), &["verify"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).contains("orphan      ops/old"));
}

#[test]
fn verify_fails_on_a_broken_link() {
    let dir = clean();
    write(
        dir.path(),
        ".rosetta/areas/ops.md",
        &ONLY_FRESH_OP.replace("1. Do it.", "1. [Do it](ops/missing)."),
    );
    let output = run(dir.path(), &["verify"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).contains(
        "problem     .rosetta/areas/ops.md:9: link target \"ops/missing\" is not an operation or data"
    ));
}

#[test]
fn verify_fails_on_version_2_anchors() {
    let dir = clean();
    write(
        dir.path(),
        ".rosetta/anchors.json",
        r#"{"version":2,"operations":{}}"#,
    );
    let output = run(dir.path(), &["verify"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).contains("unsupported anchors.json version 2; expected 5"));
}

#[test]
fn verify_fails_on_unanchored() {
    let dir = clean();
    write(dir.path(), ".rosetta/areas/ops.md", OPS);
    let output = run(dir.path(), &["verify"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).contains("unanchored  ops/unanchored-op"));
}

#[test]
fn verify_fails_on_problem() {
    let dir = clean();
    write(dir.path(), ".rosetta/areas/bad.md", "text\n");
    let output = run(dir.path(), &["verify"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).contains("problem     .rosetta/areas/bad.md:1"));
}

#[test]
fn verify_without_rosetta_dir_exits_2() {
    let dir = TempDir::new().unwrap();
    let output = run(dir.path(), &["verify"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("no .rosetta/ directory"));
    assert_eq!(stdout(&output), "");
}

#[test]
fn verify_area_passes_and_unknown_area_exits_2() {
    let dir = clean();
    let ok = run(dir.path(), &["verify", "--area", "ops"]);
    assert_eq!(ok.status.code(), Some(0));
    assert_eq!(stdout(&ok), "verify: ok\n");

    let unknown = run(dir.path(), &["verify", "--area", "nope"]);
    assert_eq!(unknown.status.code(), Some(2));
    assert_eq!(stderr(&unknown), "rosetta verify: unknown area \"nope\"\n");
    assert_eq!(stdout(&unknown), "");
}

#[test]
fn verify_fails_while_swarm_md_exists() {
    let dir = clean();
    write(
        dir.path(),
        ".rosetta/swarm.md",
        "# Swarm\n\n## ops\n\n- src/fresh.rs\n",
    );
    let output = run(dir.path(), &["verify"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).contains(
        "problem     .rosetta/swarm.md:1: swarm.md is for planning only; delete it once every area is mapped"
    ));

    let area_ok = run(dir.path(), &["verify", "--area", "ops"]);
    assert_eq!(area_ok.status.code(), Some(0));
}

#[test]
fn hash_prints_span_sha256() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "f.txt", "a\nb\nc\n");
    let output = run(dir.path(), &["hash", "f.txt", "--lines", "1:2"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stderr(&output), "");
    assert_eq!(stdout(&output), format!("{}\n", hash(dir.path(), "f.txt")));
}

#[test]
fn hash_missing_file_exits_1() {
    let dir = TempDir::new().unwrap();
    let output = run(dir.path(), &["hash", "nope.txt", "--lines", "1:2"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout(&output), "");
    assert_eq!(stderr(&output), "rosetta: nope.txt: file missing\n");
}

#[test]
fn hash_span_past_end_exits_1() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "f.txt", "a\nb\n");
    let output = run(dir.path(), &["hash", "f.txt", "--lines", "1:3"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("span past end of file (2 lines)"));
}

#[test]
fn hash_rejects_malformed_lines() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "f.txt", "a\n");
    let output = run(dir.path(), &["hash", "f.txt", "--lines", "abc"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("expected <start>:<end>, for example 12:40"));
}

#[test]
fn hash_rejects_zero_start_line() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "f.txt", "a\n");
    let output = run(dir.path(), &["hash", "f.txt", "--lines", "0:1"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("start_line must be at least 1"));
}

#[test]
fn hash_rejects_start_after_end() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "f.txt", "a\nb\n");
    let output = run(dir.path(), &["hash", "f.txt", "--lines", "2:1"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("start_line 2 is after end_line 1"));
}

#[test]
fn hash_requires_lines() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "f.txt", "a\n");
    let output = run(dir.path(), &["hash", "f.txt"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("--lines"));
}

#[test]
fn update_appears_in_help() {
    let output = Command::new(env!("CARGO_BIN_EXE_rosetta"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(stdout(&output).contains("Update rosetta to the latest release"));
}

#[test]
fn since_flag_is_rejected() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), ".rosetta/system.md", SYSTEM);
    let output = run(dir.path(), &["--since", "HEAD"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("unexpected argument '--since'"));
}

#[test]
fn find_ranks_name_before_summary_and_prints_paths() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), ".rosetta/system.md", SYSTEM);
    write(
        dir.path(),
        ".rosetta/areas/ops.md",
        "# Ops\n\nOps holds Start.\n\n## Start\n\nWhen started, [check](ops/check-packet).\n\n1. Read [frame](data/frame).\n\n## Check packet\n\nInspects the [packet](data/packet).\n",
    );
    write(
        dir.path(),
        ".rosetta/data/net.md",
        "# Net\n\n## Packet\n\nA network packet.\n\n## Frame\n\nWraps a packet.\n",
    );

    let output = run(dir.path(), &["find", "packet"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stderr(&output), "");
    assert_eq!(
        stdout(&output),
        "operation  ops/check-packet  Check packet  Ops › Start › Check packet\n\
         data       data/packet  Packet  Ops › Start › Check packet › Packet\n\
         data       data/frame  Frame  Ops › Start › Frame\n"
    );

    let json_out = run(dir.path(), &["find", "packet", "--json"]);
    assert_eq!(json_out.status.code(), Some(0));
    assert_eq!(stderr(&json_out), "");
    let value: serde_json::Value = serde_json::from_str(&stdout(&json_out)).unwrap();
    assert_eq!(
        value,
        json!({
            "version": 5,
            "query": "packet",
            "pages": [
                {
                    "id": "ops/check-packet",
                    "kind": "operation",
                    "name": "Check packet",
                    "path": ["Ops", "Start", "Check packet"]
                },
                {
                    "id": "data/packet",
                    "kind": "data",
                    "name": "Packet",
                    "path": ["Ops", "Start", "Check packet", "Packet"]
                },
                {
                    "id": "data/frame",
                    "kind": "data",
                    "name": "Frame",
                    "path": ["Ops", "Start", "Frame"]
                }
            ]
        })
    );
}

#[test]
fn find_exits_1_when_empty_and_2_without_map() {
    let dir = TempDir::new().unwrap();
    let missing = run(dir.path(), &["find", "anything"]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(stderr(&missing).starts_with("rosetta: "));

    write(dir.path(), ".rosetta/system.md", SYSTEM);
    write(dir.path(), ".rosetta/areas/ops.md", ONLY_FRESH_OP);

    let none = run(dir.path(), &["find", "nonexistent"]);
    assert_eq!(none.status.code(), Some(1));
    assert_eq!(stdout(&none), "");
    assert_eq!(stderr(&none), "");

    let none_json = run(dir.path(), &["find", "nonexistent", "--json"]);
    assert_eq!(none_json.status.code(), Some(1));
    assert_eq!(stderr(&none_json), "");
    let value: serde_json::Value = serde_json::from_str(&stdout(&none_json)).unwrap();
    assert_eq!(
        value,
        json!({
            "version": 5,
            "query": "nonexistent",
            "pages": []
        })
    );
}

#[test]
fn show_operation_and_data_with_parts_and_json() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), ".rosetta/system.md", SYSTEM);
    write(
        dir.path(),
        ".rosetta/areas/ops.md",
        "# Ops\n\nOps holds Start.\n\n## Start\n\nWhen started, [check](ops/check-packet).\n\n1. Read [frame](data/frame).\n\n## Check packet\n\nInspects the [packet](data/packet).\n\n1. If valid:\n   1. [Log](ops/log-packet).\n\n## Log packet\n\nLogs the packet.\n",
    );
    write(
        dir.path(),
        ".rosetta/data/net.md",
        "# Net\n\n## Frame\n\nA frame.\n\n- [Packet](data/packet)\n\n## Packet\n\nAn IP packet.\n",
    );
    write(dir.path(), "src/check.rs", "fn check() {}\nfn log() {}\n");
    let sha = hash_span(dir.path(), "src/check.rs", LineSpan::new(1, 1).unwrap()).unwrap();
    write(
        dir.path(),
        ".rosetta/anchors.json",
        &format!(
            r#"{{"version":5,"procedures":{{"ops/check-packet":{{"sources":[{{"path":"src/check.rs","start_line":1,"end_line":1,"sha256":"{sha}"}}]}},"data/frame":{{"sources":[{{"path":"src/check.rs","start_line":1,"end_line":1,"sha256":"{sha}"}}]}}}}}}"#
        ),
    );

    let op_human = run(dir.path(), &["show", "ops/check-packet"]);
    assert_eq!(op_human.status.code(), Some(0));
    assert_eq!(stderr(&op_human), "");
    assert_eq!(
        stdout(&op_human),
        [
            "Check packet (operation)",
            "Path: Ops › Start › Check packet",
            "",
            "Inspects the [packet](data/packet).",
            "",
            "1. If valid:",
            "   1. [Log](ops/log-packet).",
            "",
            "Links:",
            "  data/packet  data  Packet",
            "  ops/log-packet  operation  Log packet",
            "",
            "Appears in:",
            "  ops/start",
            "",
            "Status: FRESH",
            "Sources:",
            "  src/check.rs:1-1 FRESH",
            "",
        ]
        .join("\n")
    );

    let op_json = run(dir.path(), &["show", "ops/check-packet", "--json"]);
    assert_eq!(op_json.status.code(), Some(0));
    assert_eq!(stderr(&op_json), "");
    let op_val: serde_json::Value = serde_json::from_str(&stdout(&op_json)).unwrap();
    assert_eq!(
        op_val,
        json!({
            "version": 5,
            "id": "ops/check-packet",
            "kind": "operation",
            "name": "Check packet",
            "path": ["Ops", "Start", "Check packet"],
            "summary": "Inspects the [packet](data/packet).",
            "steps": [
                {
                    "text": "If valid:",
                    "steps": [
                        {
                            "text": "[Log](ops/log-packet).",
                            "steps": []
                        }
                    ]
                }
            ],
            "parts": [],
            "links": [
                { "id": "data/packet", "kind": "data", "name": "Packet" },
                { "id": "ops/log-packet", "kind": "operation", "name": "Log packet" }
            ],
            "part_of": [],
            "appears_in": ["ops/start"],
            "status": "FRESH",
            "sources": [
                {
                    "path": "src/check.rs",
                    "start_line": 1,
                    "end_line": 1,
                    "status": "FRESH"
                }
            ]
        })
    );

    let data_json = run(dir.path(), &["show", "data/packet", "--json"]);
    assert_eq!(data_json.status.code(), Some(0));
    let data_val: serde_json::Value = serde_json::from_str(&stdout(&data_json)).unwrap();
    assert_eq!(
        data_val,
        json!({
            "version": 5,
            "id": "data/packet",
            "kind": "data",
            "name": "Packet",
            "path": ["Ops", "Start", "Check packet", "Packet"],
            "summary": "An IP packet.",
            "steps": [],
            "parts": [],
            "links": [],
            "part_of": ["data/frame"],
            "appears_in": ["ops/check-packet"],
            "status": "BROKEN",
            "sources": []
        })
    );

    let frame_json = run(dir.path(), &["show", "data/frame", "--json"]);
    assert_eq!(frame_json.status.code(), Some(0));
    let frame_val: serde_json::Value = serde_json::from_str(&stdout(&frame_json)).unwrap();
    assert_eq!(frame_val["parts"], json!(["data/packet"]));
    assert_eq!(frame_val["steps"], json!([]));
}

#[test]
fn show_unknown_id_exits_1_and_missing_map_exits_2() {
    let dir = TempDir::new().unwrap();
    let missing = run(dir.path(), &["show", "ops/start"]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(stderr(&missing).starts_with("rosetta: "));

    write(dir.path(), ".rosetta/system.md", SYSTEM);
    write(dir.path(), ".rosetta/areas/ops.md", ONLY_FRESH_OP);

    let unknown = run(dir.path(), &["show", "ops/nope"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert_eq!(stdout(&unknown), "");
    assert_eq!(stderr(&unknown), "rosetta: unknown page \"ops/nope\"\n");
}

#[test]
fn review_subcommand_is_unknown() {
    let dir = TempDir::new().unwrap();
    let out = run(dir.path(), &["review", "main"]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn anchor_writes_two_spans_validates_errors_and_removes() {
    let dir = TempDir::new().unwrap();
    let root = dir.path();

    // Missing .rosetta/ exits 2 via load_failed.
    let missing = run(root, &["anchor", "ops/fresh-op", "src/a.rs:1:2"]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(stderr(&missing).starts_with("rosetta: "));

    write(root, ".rosetta/system.md", SYSTEM);
    write(root, ".rosetta/areas/ops.md", ONLY_FRESH_OP);
    write(root, "src/a.rs", "a1\na2\na3\n");
    write(root, "src/b.rs", "b1\nb2\n");

    // Two spans in two files.
    let ok = run(
        root,
        &["anchor", "ops/fresh-op", "src/a.rs:1:2", "src/b.rs:2:2"],
    );
    assert_eq!(ok.status.code(), Some(0));
    assert_eq!(stderr(&ok), "");
    assert_eq!(
        stdout(&ok),
        "Anchored ops/fresh-op: src/a.rs 1-2, src/b.rs 2-2\n"
    );
    let anchors_val: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join(".rosetta/anchors.json")).unwrap())
            .unwrap();
    assert_eq!(anchors_val["version"], 5);
    assert_eq!(
        anchors_val["procedures"]["ops/fresh-op"]["sources"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let verified = run(root, &["verify"]);
    assert_eq!(verified.status.code(), Some(0));

    let before_bytes = fs::read(root.join(".rosetta/anchors.json")).unwrap();

    // Unknown page.
    let unknown = run(root, &["anchor", "ops/nope", "src/a.rs:1:2"]);
    assert_eq!(unknown.status.code(), Some(2));
    assert_eq!(stdout(&unknown), "");
    assert_eq!(
        stderr(&unknown),
        "rosetta anchor: unknown page \"ops/nope\"\n"
    );

    // Malformed span.
    let malformed = run(root, &["anchor", "ops/fresh-op", "src/a.rs:5"]);
    assert_eq!(malformed.status.code(), Some(2));
    assert!(stderr(&malformed).starts_with("rosetta anchor: "));

    // Span out of range.
    let oob = run(root, &["anchor", "ops/fresh-op", "src/a.rs:1:99"]);
    assert_eq!(oob.status.code(), Some(2));
    assert!(stderr(&oob).starts_with("rosetta anchor: "));

    // --remove with spans errors.
    let rem_spans = run(
        root,
        &["anchor", "ops/fresh-op", "src/a.rs:1:2", "--remove"],
    );
    assert_eq!(rem_spans.status.code(), Some(2));
    assert!(stderr(&rem_spans).starts_with("rosetta anchor: "));

    assert_eq!(
        fs::read(root.join(".rosetta/anchors.json")).unwrap(),
        before_bytes
    );

    // --remove succeeds.
    let removed = run(root, &["anchor", "ops/fresh-op", "--remove"]);
    assert_eq!(removed.status.code(), Some(0));
    assert_eq!(stderr(&removed), "");
    assert_eq!(stdout(&removed), "Removed the anchors of ops/fresh-op.\n");
    let after_val: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root.join(".rosetta/anchors.json")).unwrap())
            .unwrap();
    assert!(after_val["procedures"]["ops/fresh-op"].is_null());

    // --help lists anchor among commands.
    let help = run(root, &["--help"]);
    assert_eq!(help.status.code(), Some(0));
    assert!(stdout(&help).contains("anchor"));
}

#[test]
fn survey_exits_zero_without_rosetta_and_help_lists_survey() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/main.rs"), "fn main() {}\n").unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_rosetta"))
        .arg("survey")
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(stderr(&out), "");
    let text = stdout(&out);
    assert!(
        text.contains("Code: 1 line in 1 file, outside .rosettaignore."),
        "{text}"
    );
    assert!(text.contains("Languages: Rust 100%"), "{text}");

    let marker = rosetta::swarm::survey_marker(dir.path(), &std::env::temp_dir()).unwrap();
    let (_modified, lines) = rosetta::swarm::read_survey_marker(&marker).unwrap();
    assert_eq!(lines, 1);
    let _ = fs::remove_file(marker);

    let help = Command::new(env!("CARGO_BIN_EXE_rosetta"))
        .arg("--help")
        .output()
        .unwrap();
    assert_eq!(help.status.code(), Some(0));
    assert!(stdout(&help).contains("survey"));
}

#[test]
fn swarm_exits_0_when_ready_1_on_problem_and_2_without_map() {
    let empty = TempDir::new().unwrap();
    let missing = Command::new(env!("CARGO_BIN_EXE_rosetta"))
        .arg("swarm")
        .current_dir(empty.path())
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(2));

    let dir = TempDir::new().unwrap();
    let root = dir.path();
    write(root, ".rosetta/system.md", "# Sys\n\nAlpha and Beta.\n");
    write(
        root,
        ".rosetta/areas/alpha.md",
        "# Alpha\n\nAlpha runs Start a.\n\n## Start a\n\nWhen started, run.\n",
    );
    write(
        root,
        ".rosetta/areas/beta.md",
        "# Beta\n\nBeta runs Start b.\n\n## Start b\n\nWhen started, run.\n",
    );
    write(
        root,
        ".rosetta/data/shared.md",
        "# Shared\n\n## Item\n\nOne.\n",
    );
    write(root, "src/a.rs", "fn a() {}\n");
    write(root, "src/b.rs", "fn b() {}\n");
    let sha_a = hash_span(root, "src/a.rs", LineSpan::new(1, 1).unwrap()).unwrap();
    let sha_b = hash_span(root, "src/b.rs", LineSpan::new(1, 1).unwrap()).unwrap();
    let sa = format!(r#"{{"path":"src/a.rs","start_line":1,"end_line":1,"sha256":"{sha_a}"}}"#);
    let sb = format!(r#"{{"path":"src/b.rs","start_line":1,"end_line":1,"sha256":"{sha_b}"}}"#);
    write(
        root,
        ".rosetta/anchors.json",
        &format!(
            r#"{{"version":5,"procedures":{{"alpha/start-a":{{"sources":[{sa}]}},"beta/start-b":{{"sources":[{sb}]}},"data/item":{{"sources":[{sa}]}}}}}}"#
        ),
    );

    // Without swarm.md: exits 1.
    let no_swarm = run(root, &["swarm"]);
    assert_eq!(no_swarm.status.code(), Some(1));
    assert!(stdout(&no_swarm).contains(".rosetta/swarm.md does not exist"));

    // With complete swarm.md: exits 0 and prints two prompts.
    write(
        root,
        ".rosetta/swarm.md",
        "# Swarm\n\n## alpha\n\n- src/a.rs\n\n## beta\n\n- src/b.rs\n",
    );
    let ok = run(root, &["swarm"]);
    assert_eq!(ok.status.code(), Some(0));
    assert_eq!(stderr(&ok), "");
    assert_eq!(
        stdout(&ok),
        "\
Run the command `rosetta spec` and follow its section \"Mapping one area\" to map the area alpha.
Run the command `rosetta spec` and follow its section \"Mapping one area\" to map the area beta.
"
    );
}
