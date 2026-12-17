use std::collections::BTreeMap;

use rosetta::anchor::{Anchors, LineSpan, Source};
use rosetta::map::{load_files, Map};
use rosetta::review::{check_change_map, compare, read_check, Flag};

fn map_from(files: &[(&str, &str)]) -> Map {
    let tree: BTreeMap<String, String> = files
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    load_files(&tree)
}

fn anchors_from(items: &[(&str, &str, usize, usize, &str)]) -> Anchors {
    let mut procedures: BTreeMap<String, Vec<Source>> = BTreeMap::new();
    for &(id, path, start, end, sha) in items {
        procedures.entry(id.to_string()).or_default().push(Source {
            path: path.to_string(),
            span: LineSpan::new(start, end).unwrap(),
            sha256: sha.to_string(),
        });
    }
    Anchors { procedures }
}

#[test]
fn flags_stale_page_in_change_map() {
    let before = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Start.\n\n## Start\n\nRuns start.\n\n1. Do one.\n",
        ),
    ]);
    let after = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Start.\n\n## Start\n\nRuns start.\n\n1. Do two.\n",
        ),
    ]);
    let change = after.clone();
    let before_a = anchors_from(&[("core/start", "src/lib.rs", 1, 3, "aaa")]);
    let after_a = anchors_from(&[("core/start", "src/lib.rs", 1, 3, "bbb")]);
    let cmp = compare(&before, &before_a, &after, &after_a);

    let (flags, also) = check_change_map(
        &before,
        &before_a,
        &after,
        &after_a,
        &change,
        &cmp,
        &["core/start".to_string()],
    );
    assert_eq!(
        flags,
        vec![Flag {
            id: "core/start".into(),
            text: "The change's map does not match its code here.".into(),
        }]
    );
    assert!(also.is_empty());
}

#[test]
fn flags_rewritten_page_whose_code_did_not_change() {
    let before = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Start.\n\n## Start\n\nRuns start.\n\n1. Do one.\n",
        ),
    ]);
    let after = before.clone();
    let change = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Start.\n\n## Start\n\nRewritten start.\n\n1. Do one.\n",
        ),
    ]);
    let same_a = anchors_from(&[("core/start", "src/lib.rs", 1, 3, "same")]);
    let cmp = compare(&before, &same_a, &after, &same_a);

    let (flags, also) = check_change_map(&before, &same_a, &after, &same_a, &change, &cmp, &[]);
    assert_eq!(
        flags,
        vec![Flag {
            id: "core/start".into(),
            text: "The change's map rewrites this page, whose code did not change.".into(),
        }]
    );
    assert_eq!(also, vec!["Start".to_string()]);
}

#[test]
fn flags_left_out_changes_for_changed_added_and_removed_pages() {
    let before = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Start and Old.\n\n## Start\n\nOld start.\n\n1. Do one.\n\n## Old\n\nOld op.\n\n1. Gone.\n",
        ),
    ]);
    let after = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Start and New.\n\n## Start\n\nNew start.\n\n1. Do two.\n\n## New\n\nAdded op.\n\n1. Fresh.\n",
        ),
    ]);
    // Change map keeps before's Start and Old, and omits New.
    let change = before.clone();
    let before_a = anchors_from(&[
        ("core/start", "src/lib.rs", 1, 3, "a1"),
        ("core/old", "src/lib.rs", 4, 6, "a2"),
    ]);
    let after_a = anchors_from(&[
        ("core/start", "src/lib.rs", 1, 3, "b1"),
        ("core/new", "src/lib.rs", 7, 9, "b3"),
    ]);
    let cmp = compare(&before, &before_a, &after, &after_a);

    let (flags, also) = check_change_map(&before, &before_a, &after, &after_a, &change, &cmp, &[]);
    assert_eq!(
        flags,
        vec![
            Flag {
                id: "core/start".into(),
                text: "The change's map leaves out this change.".into(),
            },
            Flag {
                id: "core/new".into(),
                text: "The change's map leaves out this change.".into(),
            },
            Flag {
                id: "core/old".into(),
                text: "The change's map leaves out this change.".into(),
            },
        ]
    );
    assert_eq!(also, vec!["New".to_string(), "Old".to_string()]);
}

#[test]
fn flags_page_change_map_rewrites_outside_change_set_and_lists_in_also_flags() {
    let before = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Start and Helper.\n\n## Start\n\nRuns start.\n\n1. Do one.\n\n## Helper\n\nHelps.\n\n1. Help.\n",
        ),
    ]);
    // After keeps Helper's text identical even though its code hash changed (code_only).
    let after = before.clone();
    let change = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Start and Helper.\n\n## Start\n\nRuns start.\n\n1. Do one.\n\n## Helper\n\nChange map rewrote helper.\n\n1. Help.\n",
        ),
    ]);
    let before_a = anchors_from(&[
        ("core/start", "src/lib.rs", 1, 3, "a1"),
        ("core/helper", "src/lib.rs", 4, 6, "a2"),
    ]);
    let after_a = anchors_from(&[
        ("core/start", "src/lib.rs", 1, 3, "a1"),
        ("core/helper", "src/lib.rs", 4, 6, "b2"),
    ]);
    let cmp = compare(&before, &before_a, &after, &after_a);
    assert!(cmp.changed.is_empty());

    let (flags, also) = check_change_map(&before, &before_a, &after, &after_a, &change, &cmp, &[]);
    assert_eq!(
        flags,
        vec![Flag {
            id: "core/helper".into(),
            text: "The change's map rewrites this page; the code does not.".into(),
        }]
    );
    assert_eq!(also, vec!["Helper".to_string()]);
}

#[test]
fn read_check_parses_differences_no_differences_and_garbage() {
    assert_eq!(read_check("No differences.\n"), Some(vec![]));
    assert_eq!(
        read_check(
            "Intro ignored\n- core/start: It omits the retry.\n- core/helper: Different order.\n"
        ),
        Some(vec![
            Flag {
                id: "core/start".into(),
                text: "The change's map says: It omits the retry.".into(),
            },
            Flag {
                id: "core/helper".into(),
                text: "The change's map says: Different order.".into(),
            },
        ])
    );
    assert_eq!(read_check(""), None);
    assert_eq!(read_check("just some prose\n- malformed line\n"), None);
}
