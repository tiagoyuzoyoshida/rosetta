use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::{Mutex, MutexGuard};

use rosetta::review::{Candidate, Git, Merge, ReviewError};
use tempfile::TempDir;

static PROCESS_LOCK: Mutex<()> = Mutex::new(());

fn serial() -> MutexGuard<'static, ()> {
    PROCESS_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn init_repo() -> TempDir {
    let dir = TempDir::new().unwrap();
    run_git(dir.path(), &["init"]);
    run_git(dir.path(), &["branch", "-M", "main"]);
    run_git(dir.path(), &["config", "user.name", "Test"]);
    run_git(dir.path(), &["config", "user.email", "test@example.com"]);
    fs::write(dir.path().join("hello.txt"), b"hello world\n").unwrap();
    run_git(dir.path(), &["add", "hello.txt"]);
    run_git(dir.path(), &["commit", "-m", "init"]);
    dir
}

fn run_git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} failed");
}

#[test]
fn resolve_head_returns_40_hex_chars() {
    let _guard = serial();
    let dir = init_repo();
    let git = Git::new(dir.path());
    let commit = git.resolve("HEAD").unwrap();
    assert_eq!(commit.len(), 40);
    assert!(commit.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn resolve_unknown_revision_returns_unknown_revision() {
    let _guard = serial();
    let dir = init_repo();
    let git = Git::new(dir.path());
    assert_eq!(
        git.resolve("nope"),
        Err(ReviewError::UnknownRevision("nope".to_string()))
    );
}

#[test]
fn plain_dir_returns_not_a_repository() {
    let _guard = serial();
    let dir = TempDir::new().unwrap();
    let git = Git::new(dir.path());
    assert_eq!(git.git_dir(), Err(ReviewError::NotARepository));
    assert_eq!(git.resolve("HEAD"), Err(ReviewError::NotARepository));
    assert_eq!(git.check_ready(), Err(ReviewError::NotARepository));
    assert_eq!(
        ReviewError::NotARepository.to_string(),
        "Review needs a git repository. Run git init and commit your code first."
    );
}

#[test]
fn repo_without_commits_returns_no_commits() {
    let _guard = serial();
    let dir = TempDir::new().unwrap();
    run_git(dir.path(), &["init"]);
    let git = Git::new(dir.path());
    assert_eq!(git.check_ready(), Err(ReviewError::NoCommits));
    assert_eq!(
        ReviewError::NoCommits.to_string(),
        "Review compares a change with your last commit. Commit your code first."
    );

    let repo = init_repo();
    assert_eq!(Git::new(repo.path()).check_ready(), Ok(()));
}

#[test]
fn missing_program_returns_git_missing() {
    let _guard = serial();
    let dir = TempDir::new().unwrap();
    let git = Git::with_program(Path::new("/nonexistent/git-missing-bin"), dir.path());
    assert_eq!(git.git_dir(), Err(ReviewError::GitMissing));
}

#[test]
fn show_returns_committed_bytes_and_none_for_absent_path() {
    let _guard = serial();
    let dir = init_repo();
    let git = Git::new(dir.path());
    let commit = git.resolve("HEAD").unwrap();
    assert_eq!(
        git.show(&commit, "hello.txt").unwrap(),
        Some(b"hello world\n".to_vec())
    );
    assert_eq!(git.show(&commit, "missing.txt").unwrap(), None);
}

#[test]
fn git_dir_is_absolute_and_ends_with_dot_git() {
    let _guard = serial();
    let dir = init_repo();
    let git = Git::new(dir.path());
    let git_dir = git.git_dir().unwrap();
    assert!(git_dir.is_absolute());
    assert_eq!(git_dir.file_name().unwrap(), ".git");
}

#[cfg(unix)]
#[test]
fn run_forces_c_locale_for_git_child() {
    use std::os::unix::fs::PermissionsExt;

    let _guard = serial();
    let dir = init_repo();
    let recorded = dir.path().join("lc_all.txt");
    let wrapper = dir.path().join("git-wrapper.sh");
    let script = format!(
        "#!/bin/sh\nprintf '%s' \"$LC_ALL\" > \"{}\"\nexec git \"$@\"\n",
        recorded.display()
    );
    fs::write(&wrapper, script).unwrap();
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755)).unwrap();

    let git = Git::with_program(&wrapper, dir.path());
    let commit = git.resolve("HEAD").unwrap();
    assert_eq!(git.show(&commit, "missing.txt").unwrap(), None);
    assert_eq!(fs::read_to_string(&recorded).unwrap(), "C");
}

#[test]
fn head_and_branch_label_work_on_branch_and_detached() {
    let _guard = serial();
    let dir = init_repo();
    let git = Git::new(dir.path());
    let head = git.head().unwrap();
    assert_eq!(head, git.resolve("HEAD").unwrap());
    assert_eq!(git.branch_label().unwrap(), "main");

    run_git(dir.path(), &["checkout", "--detach", "HEAD"]);
    assert_eq!(git.branch_label().unwrap(), &head[..7]);
}

#[test]
fn has_uncommitted_ignores_rosetta_and_detects_other_changes() {
    let _guard = serial();
    let dir = init_repo();
    let git = Git::new(dir.path());
    assert!(!git.has_uncommitted().unwrap());

    fs::create_dir_all(dir.path().join(".rosetta")).unwrap();
    fs::write(dir.path().join(".rosetta/system.md"), b"# Demo\n").unwrap();
    assert!(!git.has_uncommitted().unwrap());

    fs::write(dir.path().join("extra.txt"), b"new\n").unwrap();
    assert!(git.has_uncommitted().unwrap());
}

#[test]
fn has_staged_ignores_rosetta_and_detects_staged_changes() {
    let _guard = serial();
    let dir = init_repo();
    let root = dir.path();
    let git = Git::new(root);

    assert!(!git.has_staged().unwrap());

    fs::create_dir_all(root.join(".rosetta")).unwrap();
    fs::write(root.join(".rosetta/system.md"), b"# Demo\n").unwrap();
    run_git(root, &["add", ".rosetta/system.md"]);
    assert!(!git.has_staged().unwrap());

    fs::write(root.join("extra.txt"), b"staged\n").unwrap();
    run_git(root, &["add", "extra.txt"]);
    assert!(git.has_staged().unwrap());
}

#[test]
fn candidates_lists_local_then_remote_excluding_current_and_remote_head() {
    let _guard = serial();
    let dir = init_repo();
    let root = dir.path();
    let base = Git::new(root).head().unwrap();

    run_git(root, &["checkout", "-b", "feature", &base]);
    fs::write(root.join("feature.txt"), b"feature\n").unwrap();
    run_git(root, &["add", "feature.txt"]);
    run_git(root, &["commit", "-m", "feature work"]);
    let feature_commit = Git::new(root).head().unwrap();

    run_git(root, &["checkout", "--detach", &base]);
    fs::write(root.join("upstream.txt"), b"upstream\n").unwrap();
    run_git(root, &["add", "upstream.txt"]);
    run_git(root, &["commit", "-m", "upstream work"]);
    let upstream_commit = Git::new(root).head().unwrap();

    run_git(root, &["checkout", "main"]);
    run_git(
        root,
        &["update-ref", "refs/remotes/origin/main", &upstream_commit],
    );
    run_git(
        root,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ],
    );

    let git = Git::new(root);
    let list = git.candidates().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(
        list[0],
        Candidate {
            name: "feature".to_string(),
            commit: feature_commit,
            remote: false,
            date: list[0].date.clone(),
            subject: "feature work".to_string(),
        }
    );
    assert_eq!(
        list[1],
        Candidate {
            name: "origin/main".to_string(),
            commit: upstream_commit,
            remote: true,
            date: list[1].date.clone(),
            subject: "upstream work".to_string(),
        }
    );
    assert_eq!(list[0].date.len(), 10);
}

#[test]
fn candidates_excludes_branches_at_head_and_duplicate_remote_branches() {
    let _guard = serial();
    let dir = init_repo();
    let root = dir.path();
    let head = Git::new(root).head().unwrap();

    run_git(root, &["branch", "at-head"]);
    run_git(root, &["update-ref", "refs/remotes/origin/at-head", &head]);

    run_git(root, &["checkout", "-b", "x", &head]);
    fs::write(root.join("x.txt"), b"x\n").unwrap();
    run_git(root, &["add", "x.txt"]);
    run_git(root, &["commit", "-m", "x work"]);
    let c1 = Git::new(root).head().unwrap();

    run_git(root, &["branch", "y", &c1]);
    run_git(root, &["update-ref", "refs/remotes/origin/x", &c1]);

    run_git(root, &["checkout", "--detach", &c1]);
    fs::write(root.join("y2.txt"), b"y2\n").unwrap();
    run_git(root, &["add", "y2.txt"]);
    run_git(root, &["commit", "-m", "y2 work"]);
    let c2 = Git::new(root).head().unwrap();
    run_git(root, &["update-ref", "refs/remotes/origin/y", &c2]);

    run_git(root, &["checkout", "main"]);
    let list = Git::new(root).candidates().unwrap();
    let names: Vec<&str> = list.iter().map(|c| c.name.as_str()).collect();
    assert!(!names.contains(&"at-head"));
    assert!(!names.contains(&"origin/at-head"));
    assert!(names.contains(&"x"));
    assert!(!names.contains(&"origin/x"));
    assert!(names.contains(&"y"));
    assert!(names.contains(&"origin/y"));
    assert_eq!(list.len(), 3);
}

#[test]
fn pull_request_finds_existing_ref() {
    let _guard = serial();
    let dir = init_repo();
    let git = Git::new(dir.path());
    let head = git.head().unwrap();
    run_git(dir.path(), &["update-ref", "refs/heads/pr-7", &head]);

    assert_eq!(
        git.pull_request(7).unwrap(),
        Some("refs/heads/pr-7".to_string())
    );
    assert_eq!(git.pull_request(8).unwrap(), None);
}

#[test]
fn behind_in_reports_upstream_only_when_change_contains_missing_commits() {
    let _guard = serial();
    let dir = init_repo();
    let root = dir.path();
    let base = Git::new(root).head().unwrap();

    fs::write(root.join("hello.txt"), b"upstream\n").unwrap();
    run_git(root, &["add", "hello.txt"]);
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

    // Branch off upstream_head: contains the upstream commit HEAD lacks.
    run_git(root, &["checkout", "-b", "from-upstream", &upstream_head]);
    fs::write(root.join("feat.txt"), b"feat\n").unwrap();
    run_git(root, &["add", "feat.txt"]);
    run_git(root, &["commit", "-m", "feat"]);

    // Branch off base: does not contain the upstream commit.
    run_git(root, &["checkout", "-b", "from-base", &base]);
    fs::write(root.join("other.txt"), b"other\n").unwrap();
    run_git(root, &["add", "other.txt"]);
    run_git(root, &["commit", "-m", "other"]);

    run_git(root, &["checkout", "main"]);
    let git = Git::new(root);
    assert_eq!(git.upstream().unwrap(), Some("origin/main".to_string()));
    assert_eq!(
        git.behind_in("from-upstream").unwrap(),
        Some("origin/main".to_string())
    );
    assert_eq!(git.behind_in("from-base").unwrap(), None);
}

#[test]
fn merge_clean_and_conflicting_and_extract_tree_keeps_repo_index_intact() {
    let _guard = serial();
    let dir = init_repo();
    let root = dir.path();
    let base = Git::new(root).head().unwrap();

    run_git(root, &["checkout", "-b", "clean-branch", &base]);
    fs::write(root.join("added.txt"), b"from branch\n").unwrap();
    run_git(root, &["add", "added.txt"]);
    run_git(root, &["commit", "-m", "add file"]);

    run_git(root, &["checkout", "-b", "conflict-branch", &base]);
    fs::write(root.join("hello.txt"), b"branch change\n").unwrap();
    run_git(root, &["add", "hello.txt"]);
    run_git(root, &["commit", "-m", "conflict change"]);

    run_git(root, &["checkout", "main"]);
    fs::write(root.join("hello.txt"), b"main change\n").unwrap();
    run_git(root, &["add", "hello.txt"]);
    run_git(root, &["commit", "-m", "main change"]);

    let git = Git::new(root);
    let Merge::Clean(tree) = git.merge("clean-branch").unwrap() else {
        panic!("expected clean merge");
    };
    assert_eq!(
        git.merge("conflict-branch").unwrap(),
        Merge::Conflicts(vec!["hello.txt".to_string()])
    );

    let repo_index = git.git_dir().unwrap().join("index");
    let index_before = fs::read(&repo_index).unwrap();
    let extract_dir = TempDir::new().unwrap();
    let scratch_index = TempDir::new().unwrap();
    git.extract_tree(
        &tree,
        extract_dir.path(),
        &scratch_index.path().join("index"),
    )
    .unwrap();
    let index_after = fs::read(&repo_index).unwrap();
    assert_eq!(index_before, index_after);
    assert_eq!(
        fs::read_to_string(extract_dir.path().join("hello.txt")).unwrap(),
        "main change\n"
    );
    assert_eq!(
        fs::read_to_string(extract_dir.path().join("added.txt")).unwrap(),
        "from branch\n"
    );
}

#[test]
fn tracked_and_untracked_excludes_ignored_files() {
    let _guard = serial();
    let dir = init_repo();
    let root = dir.path();
    fs::write(root.join(".gitignore"), b"*.log\n").unwrap();
    fs::write(root.join("keep.txt"), b"keep\n").unwrap();
    fs::write(root.join("ignore.log"), b"skip\n").unwrap();

    let git = Git::new(root);
    let paths = git.tracked_and_untracked().unwrap();
    assert!(paths.contains(&"hello.txt".to_string()));
    assert!(paths.contains(&"keep.txt".to_string()));
    assert!(paths.contains(&".gitignore".to_string()));
    assert!(!paths.contains(&"ignore.log".to_string()));
}
