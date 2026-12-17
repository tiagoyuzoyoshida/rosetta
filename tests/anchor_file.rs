use std::fs;

use rosetta::anchor::{
    parse_anchors, read_anchors, Anchors, LineSpan, Problem, Source, ANCHORS_PATH,
};
use tempfile::TempDir;

fn sha(digit: char) -> String {
    digit.to_string().repeat(64)
}

fn source_json(path: &str, start: usize, end: usize, sha256: &str) -> String {
    format!(r#"{{"path":"{path}","start_line":{start},"end_line":{end},"sha256":"{sha256}"}}"#)
}

fn file_json(procedures: &[(&str, Vec<String>)]) -> String {
    let entries: Vec<String> = procedures
        .iter()
        .map(|(id, sources)| format!(r#""{id}":{{"sources":[{}]}}"#, sources.join(",")))
        .collect();
    format!(r#"{{"version":5,"procedures":{{{}}}}}"#, entries.join(","))
}

fn problem(line: usize, message: &str) -> Problem {
    Problem {
        file: ANCHORS_PATH.to_string(),
        line,
        message: message.to_string(),
    }
}

fn source(path: &str, start: usize, end: usize, sha256: &str) -> Source {
    Source {
        path: path.to_string(),
        span: LineSpan::new(start, end).unwrap(),
        sha256: sha256.to_string(),
    }
}

fn anchors(procedures: Vec<(&str, Vec<Source>)>) -> Anchors {
    Anchors {
        procedures: procedures
            .into_iter()
            .map(|(id, sources)| (id.to_string(), sources))
            .collect(),
    }
}

#[test]
fn parses_project_example() {
    let json = format!(
        r#"{{
  "version": 5,
  "procedures": {{
    "training/trainer/train-step": {{
      "sources": [
        {{ "path": "src/train.rs", "start_line": 42, "end_line": 98, "sha256": "{}" }}
      ]
    }}
  }}
}}"#,
        sha('a')
    );
    let (parsed, problems) = parse_anchors(&json);
    assert!(problems.is_empty());
    assert_eq!(
        parsed,
        anchors(vec![(
            "training/trainer/train-step",
            vec![source("src/train.rs", 42, 98, &sha('a'))]
        )])
    );
}

#[test]
fn missing_file_is_a_problem() {
    let dir = TempDir::new().unwrap();
    let (parsed, problems) = read_anchors(dir.path());
    assert_eq!(parsed, Anchors::default());
    assert_eq!(problems, vec![problem(0, "missing anchors.json")]);
}

#[test]
fn unreadable_file_is_a_problem() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(ANCHORS_PATH)).unwrap();
    let (parsed, problems) = read_anchors(dir.path());
    assert_eq!(parsed, Anchors::default());
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].line, 0);
    assert!(problems[0].message.starts_with("cannot read: "));
}

#[test]
fn non_utf8_file_is_a_problem() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join(ANCHORS_PATH);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, [0xff, 0xfe]).unwrap();
    let (parsed, problems) = read_anchors(dir.path());
    assert_eq!(parsed, Anchors::default());
    assert_eq!(problems.len(), 1);
    assert!(problems[0].message.starts_with("cannot read: "));
}

#[test]
fn read_anchors_reads_the_repo_file() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join(ANCHORS_PATH);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        path,
        file_json(&[("a/b/c", vec![source_json("x.rs", 1, 2, &sha('b'))])]),
    )
    .unwrap();
    let (parsed, problems) = read_anchors(dir.path());
    assert!(problems.is_empty());
    assert_eq!(
        parsed,
        anchors(vec![("a/b/c", vec![source("x.rs", 1, 2, &sha('b'))])])
    );
}

#[test]
fn malformed_json_is_invalid_at_its_line() {
    let (parsed, problems) = parse_anchors("{\n\"version\": 2,\n\"procedures\": }\n");
    assert_eq!(parsed, Anchors::default());
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].line, 3);
    assert!(problems[0].message.starts_with("invalid anchors.json: "));
}

#[test]
fn unsupported_version_is_a_problem() {
    let (parsed, problems) = parse_anchors(r#"{"version":6,"procedures":{}}"#);
    assert_eq!(parsed, Anchors::default());
    assert_eq!(
        problems,
        vec![problem(0, "unsupported anchors.json version 6; expected 5")]
    );
}

#[test]
fn version_4_file_tells_agent_to_remap() {
    let (parsed, problems) = parse_anchors(r#"{"version":4,"procedures":{}}"#);
    assert_eq!(parsed, Anchors::default());
    assert_eq!(
        problems,
        vec![problem(
            0,
            "unsupported anchors.json version 4; expected 5 — remap with the current skill"
        )]
    );
}

#[test]
fn version_3_file_is_unsupported() {
    let (parsed, problems) = parse_anchors(r#"{"version":3,"procedures":{}}"#);
    assert_eq!(parsed, Anchors::default());
    assert_eq!(
        problems,
        vec![problem(0, "unsupported anchors.json version 3; expected 5")]
    );
}

#[test]
fn version_2_file_is_unsupported() {
    let (parsed, problems) = parse_anchors(r#"{"version":2,"operations":{}}"#);
    assert_eq!(parsed, Anchors::default());
    assert_eq!(
        problems,
        vec![problem(0, "unsupported anchors.json version 2; expected 5")]
    );
}

#[test]
fn version_1_file_is_unsupported() {
    let (parsed, problems) = parse_anchors(r#"{"version":1,"nodes":{}}"#);
    assert_eq!(parsed, Anchors::default());
    assert_eq!(
        problems,
        vec![problem(0, "unsupported anchors.json version 1; expected 5")]
    );
}

#[test]
fn unknown_field_is_invalid() {
    let (parsed, problems) = parse_anchors(r#"{"version":5,"procedures":{},"extra":1}"#);
    assert_eq!(parsed, Anchors::default());
    assert_eq!(problems.len(), 1);
    assert!(problems[0].message.starts_with("invalid anchors.json: "));
}

#[test]
fn whole_file_source_is_invalid() {
    let json = format!(
        r#"{{"version":5,"procedures":{{"a/b/c":{{"sources":[{{"path":"x.rs","end_line":3,"sha256":"{}"}}]}}}}}}"#,
        sha('a')
    );
    let (parsed, problems) = parse_anchors(&json);
    assert_eq!(parsed, Anchors::default());
    assert_eq!(problems.len(), 1);
    assert!(problems[0].message.starts_with("invalid anchors.json: "));
}

#[test]
fn zero_start_line_drops_the_source() {
    let json = file_json(&[("a/b/c", vec![source_json("x.rs", 0, 3, &sha('a'))])]);
    let (parsed, problems) = parse_anchors(&json);
    assert_eq!(parsed, anchors(vec![("a/b/c", vec![])]));
    assert_eq!(
        problems,
        vec![problem(0, "a/b/c: start_line must be at least 1")]
    );
}

#[test]
fn start_after_end_drops_the_source() {
    let json = file_json(&[("a/b/c", vec![source_json("x.rs", 5, 2, &sha('a'))])]);
    let (parsed, problems) = parse_anchors(&json);
    assert_eq!(parsed, anchors(vec![("a/b/c", vec![])]));
    assert_eq!(
        problems,
        vec![problem(0, "a/b/c: start_line 5 is after end_line 2")]
    );
}

#[test]
fn bad_sha256_drops_the_source() {
    for bad in ["abc", &"A".repeat(64), &"g".repeat(64), &"a".repeat(65)] {
        let json = file_json(&[("a/b/c", vec![source_json("x.rs", 1, 2, bad)])]);
        let (parsed, problems) = parse_anchors(&json);
        assert_eq!(parsed, anchors(vec![("a/b/c", vec![])]));
        assert_eq!(
            problems,
            vec![problem(
                0,
                "a/b/c: sha256 must be 64 lowercase hex characters"
            )]
        );
    }
}

#[test]
fn non_relative_path_drops_the_source() {
    for bad in ["", "/etc/passwd", "../x.rs", "a/../x.rs"] {
        let json = file_json(&[("a/b/c", vec![source_json(bad, 1, 2, &sha('a'))])]);
        let (parsed, problems) = parse_anchors(&json);
        assert_eq!(parsed, anchors(vec![("a/b/c", vec![])]));
        assert_eq!(
            problems,
            vec![problem(0, "a/b/c: path must be repository-relative")]
        );
    }
}

#[test]
fn dotdot_inside_a_name_is_allowed() {
    let json = file_json(&[("a/b/c", vec![source_json("a..b/x.rs", 1, 2, &sha('a'))])]);
    let (_, problems) = parse_anchors(&json);
    assert!(problems.is_empty());
}

#[test]
fn only_the_first_broken_rule_is_reported() {
    let json = file_json(&[("a/b/c", vec![source_json("/x", 0, 3, "bad")])]);
    let (_, problems) = parse_anchors(&json);
    assert_eq!(
        problems,
        vec![problem(0, "a/b/c: start_line must be at least 1")]
    );
    let json = file_json(&[("a/b/c", vec![source_json("/x", 1, 3, "bad")])]);
    let (_, problems) = parse_anchors(&json);
    assert_eq!(
        problems,
        vec![problem(
            0,
            "a/b/c: sha256 must be 64 lowercase hex characters"
        )]
    );
}

#[test]
fn procedure_with_all_sources_dropped_is_kept_empty() {
    let json = file_json(&[("a/b/c", vec![source_json("x.rs", 0, 1, &sha('a'))])]);
    let (parsed, _) = parse_anchors(&json);
    assert_eq!(parsed.procedures.get("a/b/c"), Some(&vec![]));
}

#[test]
fn valid_sources_survive_a_bad_sibling() {
    let json = file_json(&[
        (
            "z/y/x",
            vec![
                source_json("one.rs", 1, 2, &sha('a')),
                source_json("/bad", 1, 2, &sha('a')),
                source_json("two.rs", 3, 4, &sha('b')),
            ],
        ),
        ("a/b/c", vec![source_json("../bad", 1, 2, &sha('a'))]),
    ]);
    let (parsed, problems) = parse_anchors(&json);
    assert_eq!(
        parsed,
        anchors(vec![
            (
                "z/y/x",
                vec![
                    source("one.rs", 1, 2, &sha('a')),
                    source("two.rs", 3, 4, &sha('b'))
                ]
            ),
            ("a/b/c", vec![]),
        ])
    );
    assert_eq!(
        problems,
        vec![
            problem(0, "a/b/c: path must be repository-relative"),
            problem(0, "z/y/x: path must be repository-relative"),
        ]
    );
}
