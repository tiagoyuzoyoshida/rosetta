use std::collections::BTreeMap;

use rosetta::anchor::{Anchors, LineSpan, Source};
use rosetta::map::{load_files, Kind, Map};
use rosetta::review::{compare, Change, Listed};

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
fn changed_entry_point_with_changed_operation_lists_both_in_reading_order() {
    let before = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Start and Work.\n\n## Start\n\nWhen started, do [work](core/work).\n\n1. Run [work](core/work).\n\n## Work\n\nOld work.\n\n1. Old step.\n",
        ),
    ]);
    let now = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Start and Work.\n\n## Start\n\nWhen started, do [work](core/work) fast.\n\n1. Run [work](core/work).\n\n## Work\n\nNew work.\n\n1. New step.\n",
        ),
    ]);
    let cmp = compare(&before, &Anchors::default(), &now, &Anchors::default());
    assert_eq!(
        cmp.changed,
        vec![
            Listed {
                id: "core/start".into(),
                name: "Start".into(),
                kind: Kind::Entry,
                path: vec!["Core".into()],
            },
            Listed {
                id: "core/work".into(),
                name: "Work".into(),
                kind: Kind::Operation,
                path: vec!["Core".into(), "Start".into()],
            },
        ]
    );
    assert_eq!(cmp.changes.get("core/start"), Some(&Change::Changed));
    assert_eq!(cmp.changes.get("core/work"), Some(&Change::Changed));
}

#[test]
fn added_operation_under_changed_parent_is_in_changes_only() {
    let before = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Start and Work.\n\n## Start\n\nWhen started, go.\n\n1. Run [work](core/work).\n\n## Work\n\nDoes work.\n\n1. Step one.\n",
        ),
    ]);
    let now = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Start, Work, and Helper.\n\n## Start\n\nWhen started, go.\n\n1. Run [work](core/work).\n\n## Work\n\nDoes work.\n\n1. Step one.\n2. Call [helper](core/helper).\n\n## Helper\n\nHelps.\n\n1. Assist.\n",
        ),
    ]);
    let cmp = compare(&before, &Anchors::default(), &now, &Anchors::default());
    assert_eq!(
        cmp.changed,
        vec![Listed {
            id: "core/work".into(),
            name: "Work".into(),
            kind: Kind::Operation,
            path: vec!["Core".into(), "Start".into()],
        }]
    );
    assert_eq!(cmp.changes.get("core/work"), Some(&Change::Changed));
    assert_eq!(cmp.changes.get("core/helper"), Some(&Change::Added));
}

#[test]
fn removed_operation_is_in_changes_only_under_changed_parent() {
    let before = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Start, Work, and Legacy.\n\n## Start\n\nWhen started, go.\n\n1. Run [work](core/work).\n\n## Work\n\nDoes work.\n\n1. Call [legacy](core/legacy).\n\n## Legacy\n\nOld.\n\n1. Gone.\n",
        ),
    ]);
    let now = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Start and Work.\n\n## Start\n\nWhen started, go.\n\n1. Run [work](core/work).\n\n## Work\n\nDoes work.\n\n1. Done.\n",
        ),
    ]);
    let cmp = compare(&before, &Anchors::default(), &now, &Anchors::default());
    assert_eq!(
        cmp.changed,
        vec![Listed {
            id: "core/work".into(),
            name: "Work".into(),
            kind: Kind::Operation,
            path: vec!["Core".into(), "Start".into()],
        }]
    );
    assert_eq!(cmp.changes.get("core/work"), Some(&Change::Changed));
    assert_eq!(cmp.changes.get("core/legacy"), Some(&Change::Removed));
}

#[test]
fn deep_change_gives_changed_page_with_canonical_path() {
    let before = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Entry, One, Two, and Leaf.\n\n## Entry\n\nWhen started, go.\n\n1. [One](core/one).\n\n## One\n\nFirst.\n\n1. [Two](core/two).\n\n## Two\n\nSecond.\n\n1. [Leaf](core/leaf).\n\n## Leaf\n\nOld leaf.\n",
        ),
    ]);
    let now = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Entry, One, Two, and Leaf.\n\n## Entry\n\nWhen started, go.\n\n1. [One](core/one).\n\n## One\n\nFirst.\n\n1. [Two](core/two).\n\n## Two\n\nSecond.\n\n1. [Leaf](core/leaf).\n\n## Leaf\n\nNew leaf.\n",
        ),
    ]);
    let cmp = compare(&before, &Anchors::default(), &now, &Anchors::default());
    assert_eq!(
        cmp.changed,
        vec![Listed {
            id: "core/leaf".into(),
            name: "Leaf".into(),
            kind: Kind::Operation,
            path: vec!["Core".into(), "Entry".into(), "One".into(), "Two".into()],
        }]
    );
}

#[test]
fn shared_changed_operation_appears_once_in_reading_order() {
    let before = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds First, Second, and Shared.\n\n## First\n\nWhen A, old.\n\n1. [Shared](core/shared).\n\n## Second\n\nWhen B, old.\n\n1. [Shared](core/shared).\n\n## Shared\n\nOld shared.\n",
        ),
    ]);
    let now = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds First, Second, and Shared.\n\n## First\n\nWhen A, new.\n\n1. [Shared](core/shared).\n\n## Second\n\nWhen B, new.\n\n1. [Shared](core/shared).\n\n## Shared\n\nNew shared.\n",
        ),
    ]);
    let cmp = compare(&before, &Anchors::default(), &now, &Anchors::default());
    let ids: Vec<&str> = cmp.changed.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ids, vec!["core/first", "core/second", "core/shared"]);
}

#[test]
fn unchanged_page_with_changed_anchor_is_in_code_only_only() {
    let files = [
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Start.\n\n## Start\n\nWhen started, go.\n\n1. Run.\n",
        ),
    ];
    let before = map_from(&files);
    let now = map_from(&files);
    let before_anchors = anchors_from(&[("core/start", "src/lib.rs", 1, 5, &"a".repeat(64))]);
    let now_anchors = anchors_from(&[("core/start", "src/lib.rs", 1, 5, &"b".repeat(64))]);

    let cmp = compare(&before, &before_anchors, &now, &now_anchors);
    assert!(cmp.changed.is_empty());
    assert!(cmp.changes.is_empty());
    assert_eq!(cmp.code_only, vec!["Start"]);
}

#[test]
fn equal_hashes_with_edited_text_are_excluded_from_change_set_and_code_only() {
    let before = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Start.\n\n## Start\n\nWhen started, old prose.\n\n1. Old step.\n",
        ),
    ]);
    let now = map_from(&[
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Start.\n\n## Start\n\nWhen started, edited prose.\n\n1. Edited step.\n",
        ),
    ]);
    let before_anchors = anchors_from(&[("core/start", "src/lib.rs", 1, 5, &"a".repeat(64))]);
    let now_anchors = anchors_from(&[("core/start", "src/lib.rs", 10, 14, &"a".repeat(64))]);

    let cmp = compare(&before, &before_anchors, &now, &now_anchors);
    assert!(cmp.changed.is_empty());
    assert!(cmp.changes.is_empty());
    assert!(cmp.code_only.is_empty());
}

#[test]
fn identical_maps_give_empty_changed_and_changes() {
    let files = [
        (".rosetta/system.md", "# App\n\nOpen Core first.\n"),
        (
            ".rosetta/areas/core.md",
            "# Core\n\nCore holds Start.\n\n## Start\n\nWhen started, go.\n\n1. Run.\n",
        ),
    ];
    let before = map_from(&files);
    let now = map_from(&files);
    let cmp = compare(&before, &Anchors::default(), &now, &Anchors::default());
    assert!(cmp.changed.is_empty());
    assert!(cmp.changes.is_empty());
    assert!(cmp.code_only.is_empty());
}
