use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Branch or remote-tracking ref offered by the review picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub name: String,
    pub commit: String,
    pub remote: bool,
    pub date: String,
    pub subject: String,
}

/// Result of an in-memory tree merge via `git merge-tree`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Merge {
    Clean(String),
    Conflicts(Vec<String>),
}

/// Errors from git inspection or review snapshot I/O.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReviewError {
    GitMissing,
    NotARepository,
    NoCommits,
    UnknownRevision(String),
    Git(String),
    Io(String),
    MapStale(usize),
    Behind(String),
    Conflicts(Vec<String>),
    PullMissing(u32),
}

impl fmt::Display for ReviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReviewError::GitMissing => write!(f, "git is not installed"),
            ReviewError::NotARepository => write!(
                f,
                "Review needs a git repository. Run git init and commit your code first."
            ),
            ReviewError::NoCommits => write!(
                f,
                "Review compares a change with your last commit. Commit your code first."
            ),
            ReviewError::UnknownRevision(rev) => write!(f, "unknown revision: {rev}"),
            ReviewError::Git(message) => write!(f, "git failed: {message}"),
            ReviewError::Io(message) => write!(f, "cannot write the review snapshot: {message}"),
            ReviewError::MapStale(pages) => write!(
                f,
                "Your map does not match your current commit in {pages} pages. Update the map first."
            ),
            ReviewError::Behind(upstream) => write!(
                f,
                "Your branch is behind {upstream}. Pull it and update your map first."
            ),
            ReviewError::Conflicts(paths) => write!(
                f,
                "This change conflicts with your branch in: {}.",
                paths.join(", ")
            ),
            ReviewError::PullMissing(n) => write!(
                f,
                "Pull request {n} is not on this machine. Run the command copied to your clipboard, then pick it again."
            ),
        }
    }
}

impl std::error::Error for ReviewError {}

/// Read-only handle to `git -C <repo_root>`.
pub struct Git {
    program: PathBuf,
    repo_root: PathBuf,
}

impl Git {
    pub fn new(repo_root: &Path) -> Git {
        Git {
            program: PathBuf::from("git"),
            repo_root: repo_root.to_path_buf(),
        }
    }

    pub fn with_program(program: &Path, repo_root: &Path) -> Git {
        Git {
            program: program.to_path_buf(),
            repo_root: repo_root.to_path_buf(),
        }
    }

    /// Checks that `repo_root` is inside a git repository with at least one commit.
    pub fn check_ready(&self) -> Result<(), ReviewError> {
        let dir_out = self.run(&["rev-parse", "--git-dir"])?;
        if !dir_out.status.success() {
            return Err(ReviewError::NotARepository);
        }
        let head_out = self.run(&["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])?;
        if !head_out.status.success() {
            return Err(ReviewError::NoCommits);
        }
        Ok(())
    }

    /// Returns the absolute path to the repository's `.git` directory.
    pub fn git_dir(&self) -> Result<PathBuf, ReviewError> {
        let output = self.run(&["rev-parse", "--git-dir"])?;
        if !output.status.success() {
            return Err(classify_git_failure(&output.stderr));
        }
        let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
        self.resolve_repo_path(&raw)
    }

    fn resolve_repo_path(&self, raw: &str) -> Result<PathBuf, ReviewError> {
        let path = PathBuf::from(raw);
        let joined = if path.is_absolute() {
            path
        } else {
            self.repo_root.join(path)
        };
        if joined.is_absolute() {
            Ok(joined)
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(joined))
                .map_err(|error| ReviewError::Io(error.to_string()))
        }
    }

    /// Resolves `rev` to its full 40-character commit ID.
    pub fn resolve(&self, rev: &str) -> Result<String, ReviewError> {
        let spec = format!("{rev}^{{commit}}");
        let output = self.run(&["rev-parse", "--verify", "--quiet", &spec])?;
        if !output.status.success() {
            let err = classify_git_failure(&output.stderr);
            return Err(match err {
                ReviewError::NotARepository => ReviewError::NotARepository,
                ReviewError::Git(msg) if !msg.is_empty() => ReviewError::Git(msg),
                _ => ReviewError::UnknownRevision(rev.to_string()),
            });
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    /// Resolves `HEAD` to its full 40-character commit ID.
    pub fn head(&self) -> Result<String, ReviewError> {
        self.resolve("HEAD")
    }

    /// Returns the current branch name, or the first 7 characters of `HEAD` when detached.
    pub fn branch_label(&self) -> Result<String, ReviewError> {
        if let Some(branch) = self.current_branch()? {
            return Ok(branch);
        }
        let commit = self.head()?;
        Ok(commit.chars().take(7).collect())
    }

    /// Returns the upstream tracking branch of `HEAD`, or `None` if none is configured.
    pub fn upstream(&self) -> Result<Option<String>, ReviewError> {
        let output = self.run(&["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"])?;
        if output.status.success() {
            return Ok(Some(
                String::from_utf8_lossy(&output.stdout).trim().to_string(),
            ));
        }
        match classify_git_failure(&output.stderr) {
            ReviewError::NotARepository => Err(ReviewError::NotARepository),
            _ => Ok(None),
        }
    }

    /// Returns `true` when the working tree has changes outside `.rosetta/`.
    pub fn has_uncommitted(&self) -> Result<bool, ReviewError> {
        let output = self.run(&[
            "status",
            "--porcelain",
            "--untracked-files=all",
            "--",
            ".",
            ":(exclude).rosetta",
        ])?;
        if !output.status.success() {
            return Err(classify_git_failure(&output.stderr));
        }
        Ok(!output.stdout.is_empty())
    }

    /// Returns `true` when the index has staged changes outside `.rosetta/`.
    pub fn has_staged(&self) -> Result<bool, ReviewError> {
        let output = self.run(&[
            "diff",
            "--cached",
            "--quiet",
            "--",
            ".",
            ":(exclude).rosetta",
        ])?;
        match output.status.code() {
            Some(0) => Ok(false),
            Some(1) => Ok(true),
            _ => Err(classify_git_failure(&output.stderr)),
        }
    }

    /// Writes the current index as a tree object using a copy of the index file, returning its hash.
    pub fn index_tree(&self) -> Result<String, ReviewError> {
        let git_dir = self.git_dir()?;
        let index_out = self.run(&["rev-parse", "--git-path", "index"])?;
        if !index_out.status.success() {
            return Err(classify_git_failure(&index_out.stderr));
        }
        let repo_index =
            self.resolve_repo_path(String::from_utf8_lossy(&index_out.stdout).trim())?;
        let staged_dir = git_dir.join("rosetta").join("review");
        std::fs::create_dir_all(&staged_dir).map_err(|error| ReviewError::Io(error.to_string()))?;
        let staged_index = staged_dir.join("staged-index");
        std::fs::copy(&repo_index, &staged_index)
            .map_err(|error| ReviewError::Io(error.to_string()))?;

        let output = self.run_with_index(&["write-tree"], Some(&staged_index))?;
        if !output.status.success() {
            return Err(classify_git_failure(&output.stderr));
        }
        let tree = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if tree.is_empty() {
            return Err(ReviewError::Git("write-tree returned no tree".to_string()));
        }
        Ok(tree)
    }

    /// Lists local branches (excluding the current one) followed by remote-tracking branches,
    /// omitting branches at `HEAD` and remote-tracking branches matching a listed local branch at the same commit.
    pub fn candidates(&self) -> Result<Vec<Candidate>, ReviewError> {
        let head = self.head()?;
        let current = self.current_branch()?;
        let mut out = Vec::new();
        for (prefix, remote) in [("refs/heads", false), ("refs/remotes", true)] {
            let output = self.run(&[
                "for-each-ref",
                "--sort=-committerdate",
                "--format=%(refname)%09%(refname:short)%09%(objectname)%09%(committerdate:short)%09%(subject)",
                prefix,
            ])?;
            if !output.status.success() {
                return Err(classify_git_failure(&output.stderr));
            }
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                let mut parts = line.splitn(5, '\t');
                let (Some(refname), Some(short), Some(commit), Some(date), Some(subject)) = (
                    parts.next(),
                    parts.next(),
                    parts.next(),
                    parts.next(),
                    parts.next(),
                ) else {
                    continue;
                };
                if !remote && current.as_deref() == Some(short) {
                    continue;
                }
                if remote && refname.ends_with("/HEAD") {
                    continue;
                }
                if commit == head {
                    continue;
                }
                if remote
                    && short.split_once('/').is_some_and(|(_, local)| {
                        out.iter()
                            .any(|c: &Candidate| !c.remote && c.name == local && c.commit == commit)
                    })
                {
                    continue;
                }
                out.push(Candidate {
                    name: short.to_string(),
                    commit: commit.to_string(),
                    remote,
                    date: date.to_string(),
                    subject: subject.to_string(),
                });
            }
        }
        Ok(out)
    }

    /// Returns the first local ref for pull request `n`, if any exists.
    pub fn pull_request(&self, n: u32) -> Result<Option<String>, ReviewError> {
        let refs = [
            format!("refs/heads/pr-{n}"),
            format!("refs/pull/{n}/head"),
            format!("refs/remotes/origin/pr/{n}"),
        ];
        for candidate in refs {
            let output = self.run(&["show-ref", "--verify", "-q", &candidate])?;
            if output.status.success() {
                return Ok(Some(candidate));
            }
            if matches!(
                classify_git_failure(&output.stderr),
                ReviewError::NotARepository
            ) {
                return Err(ReviewError::NotARepository);
            }
        }
        Ok(None)
    }

    /// Returns `Some(upstream)` when `rev` contains upstream commits that `HEAD` lacks.
    pub fn behind_in(&self, rev: &str) -> Result<Option<String>, ReviewError> {
        let Some(upstream) = self.upstream()? else {
            return Ok(None);
        };
        let output = self.run(&["merge-base", &upstream, rev])?;
        if !output.status.success() {
            return match classify_git_failure(&output.stderr) {
                ReviewError::NotARepository => Err(ReviewError::NotARepository),
                _ => Ok(None),
            };
        }
        let base = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let range = format!("HEAD..{base}");
        let count_out = self.run(&["rev-list", "--count", &range])?;
        if !count_out.status.success() {
            return Err(classify_git_failure(&count_out.stderr));
        }
        let count: usize = String::from_utf8_lossy(&count_out.stdout)
            .trim()
            .parse()
            .map_err(|e: std::num::ParseIntError| ReviewError::Git(e.to_string()))?;
        Ok((count > 0).then_some(upstream))
    }

    /// Computes an in-memory merge of `HEAD` and `rev` without touching the working tree or index.
    pub fn merge(&self, rev: &str) -> Result<Merge, ReviewError> {
        let output = self.run(&[
            "merge-tree",
            "--write-tree",
            "--name-only",
            "--no-messages",
            "HEAD",
            rev,
        ])?;
        let text = String::from_utf8_lossy(&output.stdout);
        let mut lines = text.lines();
        match output.status.code() {
            Some(0) => {
                let tree = lines
                    .next()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ReviewError::Git("merge-tree returned no tree".to_string()))?;
                Ok(Merge::Clean(tree.to_string()))
            }
            Some(1) => {
                let _tree = lines.next();
                let paths = lines
                    .take_while(|line| !line.is_empty())
                    .map(|s| s.to_string())
                    .collect();
                Ok(Merge::Conflicts(paths))
            }
            _ => Err(classify_git_failure(&output.stderr)),
        }
    }

    /// Extracts `tree` into `dest` using `index_file` as `GIT_INDEX_FILE`.
    pub fn extract_tree(
        &self,
        tree: &str,
        dest: &Path,
        index_file: &Path,
    ) -> Result<(), ReviewError> {
        let read_out = self.run_with_index(&["read-tree", tree], Some(index_file))?;
        if !read_out.status.success() {
            return Err(classify_git_failure(&read_out.stderr));
        }
        let prefix = format!("--prefix={}/", dest.to_string_lossy().trim_end_matches('/'));
        let checkout_out =
            self.run_with_index(&["checkout-index", "-a", "-f", &prefix], Some(index_file))?;
        if !checkout_out.status.success() {
            return Err(classify_git_failure(&checkout_out.stderr));
        }
        Ok(())
    }

    /// Lists all tracked and non-ignored untracked paths relative to the repository root.
    pub fn tracked_and_untracked(&self) -> Result<Vec<String>, ReviewError> {
        let output = self.run(&["ls-files", "-z", "-co", "--exclude-standard"])?;
        if !output.status.success() {
            return Err(classify_git_failure(&output.stderr));
        }
        Ok(split_nul(&output.stdout))
    }

    /// Lists paths under `path` at `commit`.
    pub fn ls_tree(&self, commit: &str, path: &str) -> Result<Vec<String>, ReviewError> {
        let output = self.run(&["ls-tree", "-r", "--name-only", "-z", commit, "--", path])?;
        if !output.status.success() {
            return Err(classify_git_failure(&output.stderr));
        }
        Ok(split_nul(&output.stdout))
    }

    /// Reads `path` (repository-relative) at `commit`, or `None` if absent at that commit.
    pub fn show(&self, commit: &str, path: &str) -> Result<Option<Vec<u8>>, ReviewError> {
        let spec = format!("{commit}:{path}");
        let output = self.run(&["show", &spec])?;
        if output.status.success() {
            return Ok(Some(output.stdout));
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("does not exist in") || stderr.contains("exists on disk, but not in") {
            return Ok(None);
        }
        Err(classify_git_failure(&output.stderr))
    }

    fn current_branch(&self) -> Result<Option<String>, ReviewError> {
        let output = self.run(&["symbolic-ref", "-q", "--short", "HEAD"])?;
        if output.status.success() {
            return Ok(Some(
                String::from_utf8_lossy(&output.stdout).trim().to_string(),
            ));
        }
        match classify_git_failure(&output.stderr) {
            ReviewError::NotARepository => Err(ReviewError::NotARepository),
            _ => Ok(None),
        }
    }

    fn run(&self, args: &[&str]) -> Result<Output, ReviewError> {
        self.run_with_index(args, None)
    }

    fn run_with_index(
        &self,
        args: &[&str],
        index_file: Option<&Path>,
    ) -> Result<Output, ReviewError> {
        let mut cmd = Command::new(&self.program);
        cmd.env("LC_ALL", "C")
            .env("LANGUAGE", "")
            .arg("-C")
            .arg(&self.repo_root)
            .args(args);
        if let Some(index) = index_file {
            cmd.env("GIT_INDEX_FILE", index);
        }
        cmd.output().map_err(|error| match error.kind() {
            ErrorKind::NotFound => ReviewError::GitMissing,
            _ => ReviewError::Git(error.to_string()),
        })
    }
}

fn split_nul(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|b| *b == 0)
        .filter(|slice| !slice.is_empty())
        .map(|slice| String::from_utf8_lossy(slice).into_owned())
        .collect()
}

fn classify_git_failure(stderr: &[u8]) -> ReviewError {
    let text = String::from_utf8_lossy(stderr);
    let lower = text.to_ascii_lowercase();
    if lower.contains("not a git repository") {
        return ReviewError::NotARepository;
    }
    let first_line = text.lines().next().unwrap_or("").trim().to_string();
    ReviewError::Git(first_line)
}
