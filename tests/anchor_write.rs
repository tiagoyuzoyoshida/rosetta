use std::fs::{self, File};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime};

use rosetta::anchor::{
    hash_span, parse_anchors, set_sources, LineSpan, Source, WriteError, ANCHORS_PATH,
};
use tempfile::TempDir;

fn setup_repo() -> TempDir {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(".rosetta")).unwrap();
    fs::create_dir_all(dir.path().join("src")).unwrap();
    fs::write(dir.path().join("src/a.rs"), "line1\nline2\nline3\n").unwrap();
    fs::write(dir.path().join("src/b.rs"), "b1\nb2\nb3\nb4\n").unwrap();
    dir
}

#[test]
fn sets_replaces_keeps_other_and_removes_page() {
    let dir = setup_repo();
    let root = dir.path();

    let span_a = LineSpan::new(1, 2).unwrap();
    let written = set_sources(root, "core/a", Some(vec![("src/a.rs".into(), span_a)])).unwrap();
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].path, "src/a.rs");
    assert_eq!(written[0].span, span_a);
    assert_eq!(
        written[0].sha256,
        hash_span(root, "src/a.rs", span_a).unwrap()
    );

    // Manually insert a stale entry for core/b to verify it is kept untouched.
    let anchors_text = fs::read_to_string(root.join(ANCHORS_PATH)).unwrap();
    let (mut anchors, problems) = parse_anchors(&anchors_text);
    assert!(problems.is_empty(), "{problems:?}");
    let stale_source = Source {
        path: "src/b.rs".into(),
        span: LineSpan::new(2, 3).unwrap(),
        sha256: "0".repeat(64),
    };
    anchors
        .procedures
        .insert("core/b".into(), vec![stale_source.clone()]);

    let span_b = LineSpan::new(1, 4).unwrap();
    set_sources(root, "core/b", Some(vec![("src/b.rs".into(), span_b)])).unwrap();

    // Replace core/a and verify core/b stays untouched.
    let span_a2 = LineSpan::new(2, 3).unwrap();
    set_sources(root, "core/a", Some(vec![("src/a.rs".into(), span_a2)])).unwrap();

    let raw = fs::read_to_string(root.join(ANCHORS_PATH)).unwrap();
    assert!(raw.ends_with('\n'));
    let (parsed, problems) = parse_anchors(&raw);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(
        parsed.procedures["core/a"],
        vec![Source {
            path: "src/a.rs".into(),
            span: span_a2,
            sha256: hash_span(root, "src/a.rs", span_a2).unwrap(),
        }]
    );
    assert_eq!(
        parsed.procedures["core/b"],
        vec![Source {
            path: "src/b.rs".into(),
            span: span_b,
            sha256: hash_span(root, "src/b.rs", span_b).unwrap(),
        }]
    );

    // Remove core/a.
    let removed = set_sources(root, "core/a", None).unwrap();
    assert!(removed.is_empty());
    let raw = fs::read_to_string(root.join(ANCHORS_PATH)).unwrap();
    let (parsed, problems) = parse_anchors(&raw);
    assert!(problems.is_empty(), "{problems:?}");
    assert!(!parsed.procedures.contains_key("core/a"));
    assert!(parsed.procedures.contains_key("core/b"));
}

#[test]
fn span_past_end_errors_and_leaves_file_byte_identical() {
    let dir = setup_repo();
    let root = dir.path();

    set_sources(
        root,
        "core/a",
        Some(vec![("src/a.rs".into(), LineSpan::new(1, 2).unwrap())]),
    )
    .unwrap();
    let before = fs::read(root.join(ANCHORS_PATH)).unwrap();

    let err = set_sources(
        root,
        "core/b",
        Some(vec![("src/a.rs".into(), LineSpan::new(1, 99).unwrap())]),
    )
    .unwrap_err();
    assert!(matches!(err, WriteError::Span { .. }), "{err:?}");
    assert_eq!(fs::read(root.join(ANCHORS_PATH)).unwrap(), before);
    assert!(!root.join(".rosetta/anchors.lock").exists());
}

#[test]
fn stale_lock_is_taken_over() {
    let dir = setup_repo();
    let root = dir.path();

    let lock_path = root.join(".rosetta/anchors.lock");
    let lock_file = File::create(&lock_path).unwrap();
    lock_file
        .set_modified(SystemTime::now() - Duration::from_secs(60))
        .unwrap();
    drop(lock_file);

    set_sources(
        root,
        "core/a",
        Some(vec![("src/a.rs".into(), LineSpan::new(1, 1).unwrap())]),
    )
    .unwrap();
    assert!(!lock_path.exists());
    let raw = fs::read_to_string(root.join(ANCHORS_PATH)).unwrap();
    let (parsed, problems) = parse_anchors(&raw);
    assert!(problems.is_empty(), "{problems:?}");
    assert!(parsed.procedures.contains_key("core/a"));
}

#[test]
fn fresh_lock_waits_and_succeeds_when_released() {
    let dir = setup_repo();
    let root = dir.path().to_path_buf();

    let lock_path = root.join(".rosetta/anchors.lock");
    File::create(&lock_path).unwrap();

    let releaser = thread::spawn(move || {
        thread::sleep(Duration::from_millis(200));
        fs::remove_file(&lock_path).unwrap();
    });

    set_sources(
        &root,
        "core/a",
        Some(vec![("src/a.rs".into(), LineSpan::new(1, 1).unwrap())]),
    )
    .unwrap();
    releaser.join().unwrap();

    let raw = fs::read_to_string(root.join(ANCHORS_PATH)).unwrap();
    let (parsed, problems) = parse_anchors(&raw);
    assert!(problems.is_empty(), "{problems:?}");
    assert!(parsed.procedures.contains_key("core/a"));
}

#[test]
fn eight_threads_anchoring_concurrently_keep_all_eight_pages() {
    let dir = setup_repo();
    let root = Arc::new(dir.path().to_path_buf());

    let handles: Vec<_> = (0..8)
        .map(|i| {
            let root = Arc::clone(&root);
            thread::spawn(move || {
                let id = format!("core/page-{i}");
                set_sources(
                    &root,
                    &id,
                    Some(vec![("src/a.rs".into(), LineSpan::new(1, 2).unwrap())]),
                )
                .unwrap();
            })
        })
        .collect();

    for handle in handles {
        handle.join().unwrap();
    }

    let raw = fs::read_to_string(root.join(ANCHORS_PATH)).unwrap();
    let (parsed, problems) = parse_anchors(&raw);
    assert!(problems.is_empty(), "{problems:?}");
    for i in 0..8 {
        assert!(
            parsed.procedures.contains_key(&format!("core/page-{i}")),
            "missing core/page-{i}"
        );
    }
}
