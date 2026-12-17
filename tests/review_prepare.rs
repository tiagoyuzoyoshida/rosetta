use std::fs;
use std::path::Path;
use std::process::Command;

use rosetta::anchor::{hash_span, LineSpan};
use rosetta::review::{
    begin, fetch_command, pick, review_prompt, ChangeMapState, Git, ReviewError, Target,
};
use tempfile::TempDir;

fn run_git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn write_file(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, content).unwrap();
}

fn snapshot_repo_state(root: &Path) -> (String, String, String, Vec<u8>) {
    let status = run_git(root, &["status", "--porcelain"]);
    let head = run_git(root, &["rev-parse", "HEAD"]);
    let refs = run_git(root, &["for-each-ref"]);
    let git_dir = Git::new(root).git_dir().unwrap();
    let index = fs::read(git_dir.join("index")).unwrap();
    (status, head, refs, index)
}

fn write_mapped_lib(root: &Path, body: &str, summary: &str) {
    write_file(root, "src/lib.rs", body);
    write_file(
        root,
        ".rosetta/system.md",
        "# Demo\n\nA small system. Open Core first.\n",
    );
    write_file(
        root,
        ".rosetta/areas/core.md",
        &format!("# Core\n\nCore holds Run.\n\n## Run\n\n{summary}\n\n1. Return a value.\n"),
    );
    let lines = body.lines().count();
    let sha = hash_span(root, "src/lib.rs", LineSpan::new(1, lines).unwrap()).unwrap();
    let anchors = format!(
        "{{\n  \"version\": 5,\n  \"procedures\": {{\n    \"core/run\": {{\n      \"sources\": [{{\"path\": \"src/lib.rs\", \"start_line\": 1, \"end_line\": {lines}, \"sha256\": \"{sha}\"}}]\n    }}\n  }}\n}}\n"
    );
    write_file(root, ".rosetta/anchors.json", &anchors);
}

fn setup_mapped_repo() -> TempDir {
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    run_git(root, &["init"]);
    run_git(root, &["branch", "-M", "main"]);
    run_git(root, &["config", "user.name", "Test"]);
    run_git(root, &["config", "user.email", "test@example.com"]);

    write_mapped_lib(
        root,
        "pub fn run() -> i32 {\n    1\n}\n",
        "When started, runs one.",
    );
    run_git(root, &["add", "."]);
    run_git(root, &["commit", "-m", "initial"]);
    dir
}

#[test]
fn stale_map_returns_map_stale_and_writes_nothing() {
    let dir = setup_mapped_repo();
    let root = dir.path();
    let temp = TempDir::new().unwrap();
    write_file(
        root,
        ".rosetta/areas/core.md",
        "# Core\n\n## Broken\n\nMissing colon.\n",
    );
    let before_state = snapshot_repo_state(root);

    let git = Git::new(root);
    let err = begin(&git, root, &Target::Staged, temp.path()).unwrap_err();
    assert!(matches!(err, ReviewError::MapStale(n) if n > 0));
    assert!(!git.git_dir().unwrap().join("rosetta/review").exists());
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    assert_eq!(snapshot_repo_state(root), before_state);
}

#[test]
fn staged_extracts_index_content_not_unstaged_and_leaves_index_unchanged() {
    let dir = setup_mapped_repo();
    let root = dir.path();
    let temp = TempDir::new().unwrap();

    write_file(root, "src/lib.rs", "pub fn run() -> i32 {\n    10\n}\n");
    run_git(root, &["add", "src/lib.rs"]);
    write_file(root, "src/lib.rs", "pub fn run() -> i32 {\n    99\n}\n");
    let before_stage = (
        run_git(root, &["status", "--porcelain"]),
        run_git(root, &["rev-parse", "HEAD"]),
        run_git(root, &["for-each-ref"]),
        run_git(root, &["ls-files", "--stage"]),
    );

    let git = Git::new(root);
    let index_path = git.git_dir().unwrap().join("index");
    let before_index_bytes = fs::read(&index_path).unwrap();
    let before_index_mtime = fs::metadata(&index_path).unwrap().modified().unwrap();
    let begun = begin(&git, root, &Target::Staged, temp.path()).unwrap();
    assert_eq!(begun.branch, "main");
    assert_eq!(begun.change, "staged changes");
    assert_eq!(begun.tree, None);
    assert_eq!(
        fs::read_to_string(begun.work.join("src/lib.rs")).unwrap(),
        "pub fn run() -> i32 {\n    10\n}\n"
    );
    assert_eq!(
        fs::read_to_string(git.git_dir().unwrap().join("rosetta/review/change")).unwrap(),
        "staged\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("src/lib.rs")).unwrap(),
        "pub fn run() -> i32 {\n    99\n}\n"
    );
    assert_eq!(fs::read(&index_path).unwrap(), before_index_bytes);
    assert_eq!(
        fs::metadata(&index_path).unwrap().modified().unwrap(),
        before_index_mtime
    );
    assert_eq!(
        (
            run_git(root, &["status", "--porcelain"]),
            run_git(root, &["rev-parse", "HEAD"]),
            run_git(root, &["for-each-ref"]),
            run_git(root, &["ls-files", "--stage"]),
        ),
        before_stage
    );
}

#[test]
fn diverged_branch_merges_both_sides_into_working_folder() {
    let dir = setup_mapped_repo();
    let root = dir.path();
    let temp = TempDir::new().unwrap();
    let base = Git::new(root).head().unwrap();

    run_git(root, &["checkout", "-b", "feature", &base]);
    write_file(root, "src/extra.rs", "pub fn extra() {}\n");
    run_git(root, &["add", "src/extra.rs"]);
    run_git(root, &["commit", "-m", "feature adds extra"]);

    run_git(root, &["checkout", "main"]);
    write_mapped_lib(
        root,
        "pub fn run() -> i32 {\n    2\n}\n",
        "When started, runs two.",
    );
    run_git(root, &["add", "."]);
    run_git(root, &["commit", "-m", "main updates run"]);
    let before_state = snapshot_repo_state(root);

    let git = Git::new(root);
    let target = pick(&git, "feature").unwrap();
    let begun = begin(&git, root, &target, temp.path()).unwrap();
    assert_eq!(begun.change, "feature");
    assert!(begun.tree.is_some());
    assert_eq!(
        fs::read_to_string(begun.work.join("src/lib.rs")).unwrap(),
        "pub fn run() -> i32 {\n    2\n}\n"
    );
    assert_eq!(
        fs::read_to_string(begun.work.join("src/extra.rs")).unwrap(),
        "pub fn extra() {}\n"
    );
    assert_eq!(snapshot_repo_state(root), before_state);
}

#[test]
fn conflicting_branch_returns_conflicts_with_path() {
    let dir = setup_mapped_repo();
    let root = dir.path();
    let temp = TempDir::new().unwrap();
    let base = Git::new(root).head().unwrap();

    run_git(root, &["checkout", "-b", "conflict", &base]);
    write_file(root, "src/lib.rs", "pub fn run() -> i32 {\n    99\n}\n");
    run_git(root, &["add", "src/lib.rs"]);
    run_git(root, &["commit", "-m", "branch edit"]);

    run_git(root, &["checkout", "main"]);
    write_mapped_lib(
        root,
        "pub fn run() -> i32 {\n    2\n}\n",
        "When started, runs two.",
    );
    run_git(root, &["add", "."]);
    run_git(root, &["commit", "-m", "main edit"]);
    let before_state = snapshot_repo_state(root);

    let git = Git::new(root);
    let err = begin(
        &git,
        root,
        &Target::Revision("conflict".to_string()),
        temp.path(),
    )
    .unwrap_err();
    assert_eq!(err, ReviewError::Conflicts(vec!["src/lib.rs".to_string()]));
    assert!(!git.git_dir().unwrap().join("rosetta/review").exists());
    assert_eq!(snapshot_repo_state(root), before_state);
}

#[test]
fn branch_with_own_rosetta_saves_change_map_and_keeps_reader_map_in_work() {
    let dir = setup_mapped_repo();
    let root = dir.path();
    let temp = TempDir::new().unwrap();
    let base = Git::new(root).head().unwrap();

    run_git(root, &["checkout", "-b", "with-map", &base]);
    write_file(
        root,
        ".rosetta/areas/core.md",
        "# Core\n\nCore holds Run.\n\n## Run\n\nWhen started, branch map.\n\n1. Return a value.\n",
    );
    write_file(root, "src/extra.rs", "pub fn extra() {}\n");
    run_git(root, &["add", "."]);
    run_git(root, &["commit", "-m", "branch edits map"]);

    run_git(root, &["checkout", "main"]);
    let before_state = snapshot_repo_state(root);

    let git = Git::new(root);
    let begun = begin(
        &git,
        root,
        &Target::Revision("with-map".to_string()),
        temp.path(),
    )
    .unwrap();
    let change_map = begun.change_map.expect("expected change_map");
    assert_eq!(begun.change_map_state, ChangeMapState::Differs);
    assert!(begun.change_commit.is_some());
    assert!(begun.stale_in_change.is_empty());
    let records = git.git_dir().unwrap().join("rosetta/review");
    assert_eq!(change_map, records.join("change-map/.rosetta"));
    assert!(records.join("change").is_file());
    assert!(fs::read_to_string(change_map.join("areas/core.md"))
        .unwrap()
        .contains("branch map."));
    assert_eq!(
        fs::read_to_string(begun.work.join(".rosetta/areas/core.md")).unwrap(),
        fs::read_to_string(root.join(".rosetta/areas/core.md")).unwrap()
    );
    assert_eq!(snapshot_repo_state(root), before_state);
}

#[test]
fn behind_branch_returns_behind_error() {
    let dir = setup_mapped_repo();
    let root = dir.path();
    let temp = TempDir::new().unwrap();
    let base = Git::new(root).head().unwrap();

    write_mapped_lib(
        root,
        "pub fn run() -> i32 {\n    2\n}\n",
        "When started, runs two.",
    );
    run_git(root, &["add", "."]);
    run_git(root, &["commit", "-m", "upstream commit"]);
    let upstream_head = Git::new(root).head().unwrap();

    run_git(
        root,
        &["remote", "add", "origin", "https://example.com/repo.git"],
    );
    run_git(
        root,
        &["update-ref", "refs/remotes/origin/main", &upstream_head],
    );
    run_git(root, &["reset", "--hard", &base]);
    run_git(root, &["branch", "--set-upstream-to=origin/main"]);

    run_git(root, &["checkout", "-b", "from-upstream", &upstream_head]);
    write_file(root, "src/feat.rs", "pub fn feat() {}\n");
    run_git(root, &["add", "src/feat.rs"]);
    run_git(root, &["commit", "-m", "feat"]);

    run_git(root, &["checkout", "main"]);
    let before_state = snapshot_repo_state(root);

    let git = Git::new(root);
    let err = begin(
        &git,
        root,
        &Target::Revision("from-upstream".to_string()),
        temp.path(),
    )
    .unwrap_err();
    assert_eq!(err, ReviewError::Behind("origin/main".to_string()));
    assert!(!git.git_dir().unwrap().join("rosetta/review").exists());
    assert_eq!(snapshot_repo_state(root), before_state);
}

#[test]
fn pull_request_pick_and_missing_pull_request() {
    let dir = setup_mapped_repo();
    let root = dir.path();
    let temp = TempDir::new().unwrap();
    let head = Git::new(root).head().unwrap();
    run_git(root, &["update-ref", "refs/heads/pr-7", &head]);
    let before_state = snapshot_repo_state(root);

    let git = Git::new(root);
    let picked = pick(&git, "#7").unwrap();
    assert_eq!(picked, Target::Revision("#7".to_string()));
    let begun = begin(&git, root, &picked, temp.path()).unwrap();
    assert_eq!(begun.change, "#7");

    assert_eq!(pick(&git, "#8"), Err(ReviewError::PullMissing(8)));
    assert_eq!(fetch_command(8), "git fetch origin pull/8/head:pr-8");
    let before_map = begun.before_root.join(".rosetta");
    let prompt = review_prompt(&begun.work, &before_map, None);
    assert_eq!(
        prompt,
        format!(
            "Run the command `rosetta spec` and follow its section \"Updating the map for a review\" in {}: update the map there, then write corrections.md there as that section says. Run every rosetta command from that folder. The map as it was before the change is in {}.",
            begun.work.display(),
            before_map.display()
        )
    );
    assert!(prompt.contains("Updating the map for a review"));
    assert!(prompt.contains("corrections.md"));
    assert!(prompt.contains(&before_map.display().to_string()));
    assert!(!prompt.contains("check.md"));
    assert_eq!(snapshot_repo_state(root), before_state);
}

#[test]
fn change_map_states_and_stale_in_change() {
    let dir = setup_mapped_repo();
    let root = dir.path();
    let temp = TempDir::new().unwrap();
    let base = Git::new(root).head().unwrap();

    // Revision with no `.rosetta/`.
    run_git(root, &["checkout", "-b", "no-map", &base]);
    run_git(root, &["rm", "-rf", ".rosetta"]);
    write_file(root, "src/extra.rs", "pub fn extra() {}\n");
    run_git(root, &["add", "src/extra.rs"]);
    run_git(root, &["commit", "-m", "remove map"]);

    // Revision with an identical `.rosetta/`.
    run_git(root, &["checkout", "-b", "same-map", &base]);
    write_file(root, "src/extra.rs", "pub fn extra() {}\n");
    run_git(root, &["add", "src/extra.rs"]);
    run_git(root, &["commit", "-m", "same map"]);

    // Revision with a differing `.rosetta/` and stale anchor in `core/run`.
    run_git(root, &["checkout", "-b", "stale-map", &base]);
    write_file(root, "src/lib.rs", "pub fn run() -> i32 {\n    99\n}\n");
    write_file(
        root,
        ".rosetta/areas/core.md",
        "# Core\n\nCore holds Run.\n\n## Run\n\nWhen started, stale branch.\n\n1. Return a value.\n",
    );
    run_git(root, &["add", "src/lib.rs", ".rosetta/areas/core.md"]);
    run_git(root, &["commit", "-m", "stale map"]);

    // Reset main so `stale-map` doesn't conflict on src/lib.rs? Wait: `main` still has base, so merge is clean!
    run_git(root, &["checkout", "main"]);
    let git = Git::new(root);

    let none_begun = begin(
        &git,
        root,
        &Target::Revision("no-map".to_string()),
        temp.path(),
    )
    .unwrap();
    assert_eq!(none_begun.change_map_state, ChangeMapState::None);
    assert!(none_begun.change_map.is_none());
    assert!(none_begun.stale_in_change.is_empty());
    let none_before = none_begun.before_root.join(".rosetta");
    let none_prompt = review_prompt(&none_begun.work, &none_before, None);
    assert!(none_prompt.contains("Updating the map for a review"));
    assert!(none_prompt.contains("corrections.md"));
    assert!(none_prompt.contains(&none_before.display().to_string()));
    assert!(!none_prompt.contains("The change's author wrote their own map in"));
    assert!(!none_prompt.contains("check.md"));

    let same_begun = begin(
        &git,
        root,
        &Target::Revision("same-map".to_string()),
        temp.path(),
    )
    .unwrap();
    assert_eq!(same_begun.change_map_state, ChangeMapState::Same);
    assert!(same_begun.change_map.is_some());
    assert!(same_begun.stale_in_change.is_empty());
    let same_before = same_begun.before_root.join(".rosetta");
    let same_prompt = review_prompt(&same_begun.work, &same_before, None);
    assert!(same_prompt.contains("Updating the map for a review"));
    assert!(same_prompt.contains("corrections.md"));
    assert!(same_prompt.contains(&same_before.display().to_string()));
    assert!(!same_prompt.contains("The change's author wrote their own map in"));
    assert!(!same_prompt.contains("check.md"));

    let diff_begun = begin(
        &git,
        root,
        &Target::Revision("stale-map".to_string()),
        temp.path(),
    )
    .unwrap();
    assert_eq!(diff_begun.change_map_state, ChangeMapState::Differs);
    assert_eq!(diff_begun.stale_in_change, vec!["core/run".to_string()]);
    let diff_before = diff_begun.before_root.join(".rosetta");
    let prompt = review_prompt(
        &diff_begun.work,
        &diff_before,
        diff_begun.change_map.as_deref(),
    );
    assert!(prompt.contains("Updating the map for a review"));
    assert!(prompt.contains("corrections.md"));
    assert!(prompt.contains(&diff_before.display().to_string()));
    assert!(prompt.contains("The change's author wrote their own map in"));
    assert!(prompt.contains("check.md"));
    assert!(prompt.contains(&diff_begun.change_map.unwrap().display().to_string()));
}

#[test]
fn finish_deletes_work_and_records_and_succeeds_when_missing() {
    let dir = setup_mapped_repo();
    let root = dir.path();
    let temp = TempDir::new().unwrap();
    write_file(root, "src/lib.rs", "pub fn run() -> i32 {\n    42\n}\n");
    run_git(root, &["add", "src/lib.rs"]);

    let git = Git::new(root);
    let begun = begin(&git, root, &Target::Staged, temp.path()).unwrap();
    let records = git.git_dir().unwrap().join("rosetta/review");
    assert!(begun.work.exists());
    assert!(records.exists());
    assert!(!records.join("files").exists());

    rosetta::review::finish(&git, &begun.work).unwrap();
    assert!(!begun.work.exists());
    assert!(!records.exists());

    // Calling finish when nothing exists succeeds.
    rosetta::review::finish(&git, &begun.work).unwrap();
}
