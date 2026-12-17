use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::anchor::read_anchors;
use crate::map;

use super::base::{copy_dir_recursive, count_mismatches, stale_pages};
use super::git::{Git, Merge, ReviewError};

const ROSETTA_DIR: &str = ".rosetta";

/// What the reader chose to review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Staged,
    Revision(String),
}

/// State of the picked revision's `.rosetta/` relative to the reader's map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeMapState {
    None,
    Same,
    Differs,
}

/// Prepared review workspace and records under the git directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Begun {
    pub work: PathBuf,
    pub before_root: PathBuf,
    pub branch: String,
    pub change: String,
    pub head: String,
    pub tree: Option<String>,
    pub change_map: Option<PathBuf>,
    pub change_commit: Option<String>,
    pub change_map_state: ChangeMapState,
    pub stale_in_change: Vec<String>,
}

/// Resolves a picker query into a review target, or returns `PullMissing` / `UnknownRevision`.
pub fn pick(git: &Git, query: &str) -> Result<Target, ReviewError> {
    if let Some(n) = parse_pull_number(query) {
        if git.pull_request(n)?.is_none() {
            return Err(ReviewError::PullMissing(n));
        }
        return Ok(Target::Revision(query.to_string()));
    }
    git.resolve(query)?;
    Ok(Target::Revision(query.to_string()))
}

/// Returns the git command to fetch pull request `n` locally.
pub fn fetch_command(n: u32) -> String {
    format!("git fetch origin pull/{n}/head:pr-{n}")
}

/// Returns the prompt copied for the reader's agent to update the map in `work`.
pub fn review_prompt(work: &Path, before: &Path, change_map: Option<&Path>) -> String {
    let base = format!(
        "Run the command `rosetta spec` and follow its section \"Updating the map for a review\" in {}: update the map there, then write corrections.md there as that section says. Run every rosetta command from that folder. The map as it was before the change is in {}.",
        work.display(),
        before.display(),
    );
    match change_map {
        None => base,
        Some(dir) => format!(
            "{base} The change's author wrote their own map in {}; also write check.md as that section says.",
            dir.display(),
        ),
    }
}

/// Verifies the map against `HEAD` and the target, writes review records, and populates the working folder.
pub fn begin(
    git: &Git,
    repo_root: &Path,
    target: &Target,
    temp_root: &Path,
) -> Result<Begun, ReviewError> {
    let head = git.head()?;
    let branch = git.branch_label()?;
    let git_dir = git.git_dir()?;

    let current_map = map::load(repo_root).map_err(|err| ReviewError::Io(err.to_string()))?;
    let (anchors, anchor_problems) = read_anchors(repo_root);
    let pages = count_mismatches(git, &head, &current_map, &anchors, anchor_problems.len())?;
    if pages > 0 {
        return Err(ReviewError::MapStale(pages));
    }

    let resolved = match target {
        Target::Staged => {
            let tree = git.index_tree()?;
            (None, tree)
        }
        Target::Revision(query) => {
            let rev = resolve_query_ref(git, query)?;
            let commit = git.resolve(&rev)?;
            if let Some(upstream) = git.behind_in(&commit)? {
                return Err(ReviewError::Behind(upstream));
            }
            let tree = match git.merge(&commit)? {
                Merge::Clean(tree) => tree,
                Merge::Conflicts(paths) => return Err(ReviewError::Conflicts(paths)),
            };
            (Some((query.as_str(), commit)), tree)
        }
    };

    let records_dir = git_dir.join("rosetta").join("review");
    if records_dir.exists() {
        fs::remove_dir_all(&records_dir).map_err(io_err)?;
    }
    fs::create_dir_all(&records_dir).map_err(io_err)?;
    fs::write(records_dir.join("head"), format!("{head}\n")).map_err(io_err)?;

    let before_root = records_dir.join("before");
    copy_dir_recursive(&repo_root.join(ROSETTA_DIR), &before_root.join(ROSETTA_DIR))
        .map_err(io_err)?;

    let (change, tree, change_map, change_commit, change_map_state, stale_in_change) =
        match &resolved {
            (None, _) => {
                fs::write(records_dir.join("change"), "staged\n").map_err(io_err)?;
                (
                    "staged changes".to_string(),
                    None,
                    None,
                    None,
                    ChangeMapState::None,
                    Vec::new(),
                )
            }
            (Some((query, commit)), tree) => {
                fs::write(records_dir.join("change"), format!("{query}\t{commit}\n"))
                    .map_err(io_err)?;
                fs::write(records_dir.join("tree"), format!("{tree}\n")).map_err(io_err)?;
                let change_map = write_change_map(git, commit, &records_dir)?;
                let (change_map_state, stale_in_change) = match &change_map {
                    None => (ChangeMapState::None, Vec::new()),
                    Some(dir) => {
                        if dirs_equal(&repo_root.join(ROSETTA_DIR), dir).map_err(io_err)? {
                            (ChangeMapState::Same, Vec::new())
                        } else {
                            let change_root = records_dir.join("change-map");
                            let stale = match map::load(&change_root) {
                                Ok(cmap) => {
                                    let (canchors, _) = read_anchors(&change_root);
                                    stale_pages(git, commit, &cmap, &canchors)?
                                }
                                Err(_) => Vec::new(),
                            };
                            (ChangeMapState::Differs, stale)
                        }
                    }
                };
                (
                    (*query).to_string(),
                    Some(tree.clone()),
                    change_map,
                    Some(commit.clone()),
                    change_map_state,
                    stale_in_change,
                )
            }
        };

    let work = work_dir(repo_root, temp_root)?;
    if work.exists() {
        fs::remove_dir_all(&work).map_err(io_err)?;
    }
    fs::create_dir_all(&work).map_err(io_err)?;

    git.extract_tree(&resolved.1, &work, &records_dir.join("index"))?;

    let work_rosetta = work.join(ROSETTA_DIR);
    if work_rosetta.exists() {
        fs::remove_dir_all(&work_rosetta).map_err(io_err)?;
    }
    copy_dir_recursive(&repo_root.join(ROSETTA_DIR), &work_rosetta).map_err(io_err)?;

    Ok(Begun {
        work,
        before_root,
        branch,
        change,
        head,
        tree,
        change_map,
        change_commit,
        change_map_state,
        stale_in_change,
    })
}

fn parse_pull_number(query: &str) -> Option<u32> {
    query.strip_prefix('#')?.parse::<u32>().ok()
}

fn resolve_query_ref(git: &Git, query: &str) -> Result<String, ReviewError> {
    if let Some(n) = parse_pull_number(query) {
        return git.pull_request(n)?.ok_or(ReviewError::PullMissing(n));
    }
    Ok(query.to_string())
}

fn write_change_map(
    git: &Git,
    commit: &str,
    records_dir: &Path,
) -> Result<Option<PathBuf>, ReviewError> {
    let paths = git.ls_tree(commit, ROSETTA_DIR)?;
    if paths.is_empty() {
        return Ok(None);
    }
    let change_root = records_dir.join("change-map");
    for rel in paths {
        if let Some(bytes) = git.show(commit, &rel)? {
            let dest = change_root.join(&rel);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(io_err)?;
            }
            fs::write(dest, bytes).map_err(io_err)?;
        }
    }
    Ok(Some(change_root.join(ROSETTA_DIR)))
}

fn work_dir(repo_root: &Path, temp_root: &Path) -> Result<PathBuf, ReviewError> {
    let canonical = fs::canonicalize(repo_root).map_err(io_err)?;
    let digest = Sha256::digest(canonical.to_string_lossy().as_bytes());
    let mut hex = String::with_capacity(12);
    for byte in &digest[..6] {
        let _ = write!(hex, "{byte:02x}");
    }
    Ok(temp_root.join(format!("rosetta-review-{hex}")))
}

/// Deletes the review working folder and `<git dir>/rosetta/review/` if they exist.
pub fn finish(git: &Git, work: &Path) -> Result<(), ReviewError> {
    if work.exists() {
        fs::remove_dir_all(work).map_err(io_err)?;
    }
    let records_dir = git.git_dir()?.join("rosetta").join("review");
    if records_dir.exists() {
        fs::remove_dir_all(&records_dir).map_err(io_err)?;
    }
    Ok(())
}

fn dirs_equal(a: &Path, b: &Path) -> std::io::Result<bool> {
    let mut files_a = Vec::new();
    let mut files_b = Vec::new();
    collect_files(a, Path::new(""), &mut files_a)?;
    collect_files(b, Path::new(""), &mut files_b)?;
    files_a.sort();
    files_b.sort();
    if files_a != files_b {
        return Ok(false);
    }
    for rel in files_a {
        if fs::read(a.join(&rel))? != fs::read(b.join(&rel))? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn collect_files(root: &Path, rel: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let dir = root.join(rel);
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let child_rel = rel.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            collect_files(root, &child_rel, out)?;
        } else {
            out.push(child_rel);
        }
    }
    Ok(())
}

fn io_err(err: std::io::Error) -> ReviewError {
    ReviewError::Io(err.to_string())
}
