use std::fs;

use rosetta::anchor::{hash_content, hash_span, BrokenReason, LineSpan, LineSpanError};
use tempfile::TempDir;

const HASH_ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

fn write(dir: &TempDir, name: &str, content: &str) {
    fs::write(dir.path().join(name), content).unwrap();
}

fn span(start_line: usize, end_line: usize) -> LineSpan {
    LineSpan::new(start_line, end_line).unwrap()
}

fn hash(dir: &TempDir, name: &str, span: LineSpan) -> Result<String, BrokenReason> {
    hash_span(dir.path(), name, span)
}

#[test]
fn hash_span_matches_known_sha256() {
    let dir = TempDir::new().unwrap();
    write(&dir, "abc.txt", "abc");
    assert_eq!(hash(&dir, "abc.txt", span(1, 1)).unwrap(), HASH_ABC);
}

#[test]
fn hash_span_hashes_inclusive_line_span() {
    let dir = TempDir::new().unwrap();
    write(&dir, "full.txt", "a\nb\nc\nd\n");
    write(&dir, "middle.txt", "b\nc\n");
    assert_eq!(
        hash(&dir, "full.txt", span(2, 3)).unwrap(),
        hash(&dir, "middle.txt", span(1, 2)).unwrap()
    );
}

#[test]
fn hash_span_counts_last_line_without_newline() {
    let dir = TempDir::new().unwrap();
    write(&dir, "full.txt", "a\nb");
    write(&dir, "last.txt", "b");
    assert_eq!(
        hash(&dir, "full.txt", span(2, 2)).unwrap(),
        hash(&dir, "last.txt", span(1, 1)).unwrap()
    );
}

#[test]
fn empty_file_span_is_out_of_range() {
    let dir = TempDir::new().unwrap();
    write(&dir, "empty.txt", "");
    assert_eq!(
        hash(&dir, "empty.txt", span(1, 1)),
        Err(BrokenReason::SpanOutOfRange { line_count: 0 })
    );
}

#[test]
fn span_past_end_is_broken() {
    let dir = TempDir::new().unwrap();
    write(&dir, "a.txt", "1\n2\n3\n4\n");
    assert_eq!(
        hash(&dir, "a.txt", span(3, 9)),
        Err(BrokenReason::SpanOutOfRange { line_count: 4 })
    );
}

#[test]
fn missing_file_is_broken() {
    let dir = TempDir::new().unwrap();
    assert_eq!(
        hash(&dir, "gone.txt", span(1, 1)),
        Err(BrokenReason::FileMissing)
    );
}

#[test]
fn unreadable_file_is_broken() {
    let dir = TempDir::new().unwrap();
    fs::create_dir(dir.path().join("a_directory")).unwrap();
    assert!(matches!(
        hash(&dir, "a_directory", span(1, 1)),
        Err(BrokenReason::Unreadable(_))
    ));
}

#[test]
fn line_span_rejects_zero_start() {
    assert_eq!(LineSpan::new(0, 3), Err(LineSpanError::ZeroStart));
}

#[test]
fn line_span_rejects_start_after_end() {
    assert_eq!(
        LineSpan::new(5, 2),
        Err(LineSpanError::StartAfterEnd {
            start_line: 5,
            end_line: 2
        })
    );
}

#[test]
fn broken_reason_codes() {
    assert_eq!(BrokenReason::FileMissing.code(), "file_missing");
    assert_eq!(BrokenReason::Unreadable(String::new()).code(), "unreadable");
    assert_eq!(
        BrokenReason::SpanOutOfRange { line_count: 0 }.code(),
        "span_out_of_range"
    );
}

#[test]
fn span_out_of_range_display_is_singular_for_one_line() {
    assert_eq!(
        BrokenReason::SpanOutOfRange { line_count: 1 }.to_string(),
        "span past end of file (1 line)"
    );
    assert_eq!(
        BrokenReason::SpanOutOfRange { line_count: 0 }.to_string(),
        "span past end of file (0 lines)"
    );
}

#[test]
fn hash_content_matches_hash_span_and_rejects_out_of_range() {
    let dir = TempDir::new().unwrap();
    write(&dir, "a.txt", "alpha\nbeta\ngamma\n");
    let bytes = fs::read(dir.path().join("a.txt")).unwrap();
    assert_eq!(
        hash_content(&bytes, span(2, 3)).unwrap(),
        hash(&dir, "a.txt", span(2, 3)).unwrap()
    );
    assert_eq!(
        hash_content(&bytes, span(2, 5)),
        Err(BrokenReason::SpanOutOfRange { line_count: 3 })
    );
}
