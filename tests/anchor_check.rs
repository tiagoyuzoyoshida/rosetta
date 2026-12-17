use std::collections::BTreeSet;
use std::fs;

use rosetta::anchor::{
    check, hash_span, Anchors, BrokenReason, LineSpan, Report, Source, SourceStatus, Status,
};
use tempfile::TempDir;

const HASH_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
const OP: &str = "a/b/c";

fn write(dir: &TempDir, name: &str, content: &str) {
    fs::write(dir.path().join(name), content).unwrap();
}

fn span(start_line: usize, end_line: usize) -> LineSpan {
    LineSpan::new(start_line, end_line).unwrap()
}

fn hash(dir: &TempDir, name: &str, span: LineSpan) -> String {
    hash_span(dir.path(), name, span).unwrap()
}

fn source(path: &str, span: LineSpan, sha256: &str) -> Source {
    Source {
        path: path.to_string(),
        span,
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

fn ids(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| name.to_string()).collect()
}

fn check_one(dir: &TempDir, sources: Vec<Source>) -> Report {
    check(dir.path(), &anchors(vec![(OP, sources)]), &ids(&[OP]))
}

fn only_status(dir: &TempDir, source: Source) -> SourceStatus {
    check_one(dir, vec![source]).procedures[0].sources[0]
        .status
        .clone()
}

#[test]
fn fresh_when_unchanged() {
    let dir = TempDir::new().unwrap();
    write(&dir, "a.txt", "abc");
    let source = source("a.txt", span(1, 1), HASH_ABC);
    assert_eq!(only_status(&dir, source), SourceStatus::Fresh);
}

#[test]
fn fresh_after_edit_outside_span() {
    let dir = TempDir::new().unwrap();
    write(&dir, "a.txt", "a\nb\nc\n");
    let recorded = hash(&dir, "a.txt", span(2, 2));
    write(&dir, "a.txt", "changed\nb\nc\n");
    assert_eq!(
        only_status(&dir, source("a.txt", span(2, 2), &recorded)),
        SourceStatus::Fresh
    );
}

#[test]
fn stale_after_edit_inside_span_carries_actual_hash() {
    let dir = TempDir::new().unwrap();
    write(&dir, "a.txt", "a\nb\nc\n");
    let recorded = hash(&dir, "a.txt", span(2, 2));
    write(&dir, "a.txt", "a\nchanged\nc\n");
    let actual_sha256 = hash(&dir, "a.txt", span(2, 2));
    assert_eq!(
        only_status(&dir, source("a.txt", span(2, 2), &recorded)),
        SourceStatus::Stale { actual_sha256 }
    );
}

#[test]
fn missing_file_is_broken() {
    let dir = TempDir::new().unwrap();
    assert_eq!(
        only_status(&dir, source("gone.txt", span(1, 1), &"a".repeat(64))),
        SourceStatus::Broken(BrokenReason::FileMissing)
    );
}

#[test]
fn span_past_end_is_broken() {
    let dir = TempDir::new().unwrap();
    write(&dir, "a.txt", "1\n2\n3\n4\n");
    assert_eq!(
        only_status(&dir, source("a.txt", span(3, 9), &"a".repeat(64))),
        SourceStatus::Broken(BrokenReason::SpanOutOfRange { line_count: 4 })
    );
}

#[test]
fn procedure_status_is_worst_of_sources() {
    let dir = TempDir::new().unwrap();
    write(&dir, "fresh.txt", "abc");
    write(&dir, "stale.txt", "abcd");
    let fresh = source("fresh.txt", span(1, 1), HASH_ABC);
    let stale = source("stale.txt", span(1, 1), HASH_ABC);
    let broken = source("gone.txt", span(1, 1), &"a".repeat(64));

    let status = |sources: Vec<Source>| check_one(&dir, sources).procedures[0].status;

    assert_eq!(status(vec![fresh.clone()]), Status::Fresh);
    assert_eq!(status(vec![fresh.clone(), stale.clone()]), Status::Stale);
    assert_eq!(status(vec![fresh, stale, broken]), Status::Broken);
}

#[test]
fn procedure_without_sources_is_broken() {
    let dir = TempDir::new().unwrap();
    let report = check_one(&dir, vec![]);
    assert_eq!(report.procedures[0].status, Status::Broken);
    assert!(report.procedures[0].sources.is_empty());
}

#[test]
fn procedures_are_in_id_order() {
    let dir = TempDir::new().unwrap();
    let report = check(
        dir.path(),
        &anchors(vec![("b/b/b", vec![]), ("a/a/a", vec![])]),
        &ids(&["a/a/a", "b/b/b"]),
    );
    let order: Vec<&str> = report.procedures.iter().map(|op| op.id.as_str()).collect();
    assert_eq!(order, ["a/a/a", "b/b/b"]);
}

#[test]
fn orphans_are_sorted_and_not_in_procedures() {
    let dir = TempDir::new().unwrap();
    let report = check(
        dir.path(),
        &anchors(vec![("z/z/z", vec![]), (OP, vec![]), ("m/m/m", vec![])]),
        &ids(&[OP]),
    );
    assert_eq!(report.orphans, ["m/m/m", "z/z/z"]);
    assert_eq!(report.procedures.len(), 1);
    assert_eq!(report.procedures[0].id, OP);
}

#[test]
fn unanchored_are_sorted() {
    let dir = TempDir::new().unwrap();
    let report = check(
        dir.path(),
        &anchors(vec![(OP, vec![])]),
        &ids(&["z/z/z", OP, "m/m/m"]),
    );
    assert_eq!(report.unanchored, ["m/m/m", "z/z/z"]);
}

#[test]
fn count_by_status() {
    let dir = TempDir::new().unwrap();
    write(&dir, "fresh.txt", "abc");
    write(&dir, "stale.txt", "abcd");
    let report = check(
        dir.path(),
        &anchors(vec![
            ("a/a/a", vec![source("fresh.txt", span(1, 1), HASH_ABC)]),
            ("b/b/b", vec![source("stale.txt", span(1, 1), HASH_ABC)]),
            ("c/c/c", vec![]),
            ("d/d/d", vec![]),
        ]),
        &ids(&["a/a/a", "b/b/b", "c/c/c", "d/d/d"]),
    );
    assert_eq!(report.count(Status::Fresh), 1);
    assert_eq!(report.count(Status::Stale), 1);
    assert_eq!(report.count(Status::Broken), 2);
}

#[test]
fn status_text() {
    assert_eq!(Status::Fresh.text(), "FRESH");
    assert_eq!(Status::Stale.text(), "STALE");
    assert_eq!(Status::Broken.text(), "BROKEN");
}
