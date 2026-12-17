use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use rosetta::anchor::{
    code_files, coverage, find_unmapped, hash_span, Anchors, CodeFile, Coverage, LineSpan, Problem,
    Source,
};
use tempfile::TempDir;

fn write(dir: &Path, relative: &str, content: &str) {
    let path = dir.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn anchors_for(dir: &Path, path: &str) -> Anchors {
    let span = LineSpan::new(1, 1).unwrap();
    let sha256 = hash_span(dir, path, span).unwrap();
    Anchors {
        procedures: [(
            "m/p/f".to_string(),
            vec![Source {
                path: path.to_string(),
                span,
                sha256,
            }],
        )]
        .into(),
    }
}

fn unmapped_fixture() -> (TempDir, Anchors) {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "src/a.rs", "a\n");
    write(dir.path(), "src/extra/x.rs", "x\n");
    write(dir.path(), "docs/guide.md", "g\n");
    write(dir.path(), "docs/deep/more.md", "m\n");
    write(dir.path(), "target/out.bin", "o\n");
    write(dir.path(), ".rosetta/anchors.json", "{}");
    write(dir.path(), "README.md", "r\n");
    fs::create_dir(dir.path().join("empty")).unwrap();
    let anchors = anchors_for(dir.path(), "src/a.rs");
    (dir, anchors)
}

#[test]
fn unmapped_lists_highest_anchor_free_directories() {
    let (dir, anchors) = unmapped_fixture();
    let (unmapped, problems) = find_unmapped(dir.path(), &anchors);
    assert_eq!(unmapped, ["src/extra/"]);
    assert!(problems.is_empty());
}

#[test]
fn unmapped_uses_repo_rosettaignore() {
    let (dir, anchors) = unmapped_fixture();
    write(
        dir.path(),
        ".rosetta/.rosettaignore",
        ".rosetta/\ndocs/\ntarget/\n",
    );
    let (unmapped, problems) = find_unmapped(dir.path(), &anchors);
    assert_eq!(unmapped, ["src/extra/"]);
    assert!(problems.is_empty());
}

#[test]
fn unmapped_uses_default_rules_without_rosettaignore() {
    let (dir, anchors) = unmapped_fixture();
    assert!(!dir.path().join(".rosetta/.rosettaignore").exists());
    let (unmapped, _) = find_unmapped(dir.path(), &anchors);
    assert!(!unmapped.contains(&"target/".to_string()));
    assert!(!unmapped.contains(&".rosetta/".to_string()));
}

#[test]
fn invalid_rosettaignore_is_a_problem_and_uses_default() {
    let (dir, anchors) = unmapped_fixture();
    write(dir.path(), ".rosetta/.rosettaignore", "!keep\n");
    let (unmapped, problems) = find_unmapped(dir.path(), &anchors);
    assert_eq!(unmapped, ["src/extra/"]);
    assert_eq!(
        problems,
        vec![Problem {
            file: ".rosetta/.rosettaignore".to_string(),
            line: 1,
            message: "negation patterns are not supported".to_string(),
        }]
    );
}

#[test]
fn unlistable_directory_is_a_problem() {
    let (dir, anchors) = unmapped_fixture();
    let locked = dir.path().join("src/locked");
    fs::create_dir(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let listable = fs::read_dir(&locked).is_ok();
    let (unmapped, problems) = find_unmapped(dir.path(), &anchors);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    if listable {
        return;
    }
    assert_eq!(unmapped, ["src/extra/"]);
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].file, "src/locked/");
    assert_eq!(problems[0].line, 0);
    assert!(problems[0].message.starts_with("cannot read: "));
}

#[test]
fn directory_with_only_non_code_files_is_not_unmapped() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "notes/readme.txt", "hello\n");
    write(dir.path(), "docs/guide.md", "# Guide\n");
    let anchors = Anchors::default();

    let (unmapped, problems) = find_unmapped(dir.path(), &anchors);
    assert!(unmapped.is_empty());
    assert!(problems.is_empty());

    let (inspected, _, inspect_problems) = rosetta::anchor::inspect(dir.path(), &anchors);
    assert!(inspected.is_empty());
    assert!(inspect_problems.is_empty());
}

fn anchors_for_paths(dir: &Path, paths: &[&str]) -> Anchors {
    let span = LineSpan::new(1, 1).unwrap();
    let sources = paths
        .iter()
        .map(|path| Source {
            path: (*path).to_string(),
            span,
            sha256: hash_span(dir, path, span).unwrap(),
        })
        .collect();
    Anchors {
        procedures: [("m/p/f".to_string(), sources)].into(),
    }
}

#[test]
fn coverage_measures_anchored_code_bytes_and_ignores_non_code_and_ignored() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "src/a.rs", &"a".repeat(100));
    write(dir.path(), "src/b.py", &"b".repeat(300));
    write(dir.path(), "src/c.TS", &"c".repeat(600));
    write(dir.path(), "README.md", &"r".repeat(500));
    write(dir.path(), "tests/ignored.rs", &"t".repeat(1000));

    let none_anchored = Anchors::default();
    assert_eq!(
        coverage(dir.path(), &none_anchored),
        Coverage {
            covered: 0,
            total: 1000,
        }
    );
    assert_eq!(coverage(dir.path(), &none_anchored).percent(), Some(0));

    let one_anchored =
        anchors_for_paths(dir.path(), &["src/b.py", "README.md", "tests/ignored.rs"]);
    let cov_one = coverage(dir.path(), &one_anchored);
    assert_eq!(
        cov_one,
        Coverage {
            covered: 300,
            total: 1000,
        }
    );
    assert_eq!(cov_one.percent(), Some(30));

    let all_anchored = anchors_for_paths(
        dir.path(),
        &["src/a.rs", "src/b.py", "src/b.py", "src/c.TS"],
    );
    let cov_all = coverage(dir.path(), &all_anchored);
    assert_eq!(
        cov_all,
        Coverage {
            covered: 1000,
            total: 1000,
        }
    );
    assert_eq!(cov_all.percent(), Some(100));
}

#[test]
fn coverage_percent_is_none_when_no_code_files_exist() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "README.md", "hello\n");
    write(dir.path(), "tests/ignored.rs", "fn t() {}\n");

    let cov = coverage(dir.path(), &Anchors::default());
    assert_eq!(
        cov,
        Coverage {
            covered: 0,
            total: 0,
        }
    );
    assert_eq!(cov.percent(), None);
}

#[test]
fn code_files_lists_non_ignored_code_sorted_with_line_counts() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "main.rs", "fn main() {}\n");
    write(dir.path(), "src/a.rs", "one\ntwo");
    write(dir.path(), "src/sub/b.py", "");
    write(dir.path(), "src/sub/c.TS", "1\n2\n3\n");
    write(dir.path(), "README.md", "ignored by extension\n");
    write(dir.path(), "target/ignored.rs", "ignored by rule\n");
    write(dir.path(), ".rosetta/ignored.rs", "ignored by rule\n");

    let (files, problems) = code_files(dir.path());
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(
        files,
        vec![
            CodeFile {
                path: "main.rs".to_string(),
                lines: 1,
            },
            CodeFile {
                path: "src/a.rs".to_string(),
                lines: 2,
            },
            CodeFile {
                path: "src/sub/b.py".to_string(),
                lines: 0,
            },
            CodeFile {
                path: "src/sub/c.TS".to_string(),
                lines: 3,
            },
        ]
    );
}
