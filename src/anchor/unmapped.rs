use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;

use super::file::Anchors;
use super::ignore::{load_rules, IgnoreRules};
use super::Problem;

const CODE_EXTENSIONS: &[&str] = &[
    "rs", "py", "js", "mjs", "cjs", "ts", "tsx", "jsx", "go", "java", "kt", "kts", "scala", "c",
    "h", "cc", "cpp", "cxx", "hpp", "hh", "cs", "fs", "rb", "php", "swift", "m", "mm", "dart",
    "lua", "ex", "exs", "erl", "hrl", "hs", "ml", "mli", "clj", "cljs", "elm", "jl", "r", "zig",
    "nim", "sh", "bash", "zsh", "ps1", "pl", "pm", "vue", "svelte", "sql", "sol",
];

/// A non-ignored code file in the repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeFile {
    pub path: String,
    pub lines: u64,
}

/// Byte coverage of non-ignored code files by anchor sources.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Coverage {
    pub covered: u64,
    pub total: u64,
}

impl Coverage {
    /// Whole percentage of code bytes covered, rounded down, or `None` when `total` is 0.
    pub fn percent(self) -> Option<u64> {
        if self.total == 0 {
            None
        } else {
            Some((u128::from(self.covered) * 100 / u128::from(self.total)) as u64)
        }
    }
}

/// Directories that hold non-ignored code files (`CODE_EXTENSIONS`) but no anchored source,
/// each repository-relative and ending in `/`, sorted. Only the highest such directory is
/// listed. Symlinks are not followed. Files directly in the root are not listed. Never fails.
///
/// Ignore rules come from `.rosetta/.rosettaignore`, or the embedded default when it is
/// absent. A directory that cannot be listed is a problem and counts as empty.
pub fn find_unmapped(repo_root: &Path, anchors: &Anchors) -> (Vec<String>, Vec<Problem>) {
    let (rules, mut problems) = load_rules(repo_root);
    let anchored_paths = anchored_path_set(anchors);
    let walk = Walk {
        repo_root,
        rules: &rules,
        anchored_paths: &anchored_paths,
    };
    let mut unmapped = Vec::new();
    walk.collect_unmapped("", &mut unmapped, &mut problems);
    (unmapped, problems)
}

/// Share of non-ignored code bytes anchored by `anchors`, walking with the same ignore,
/// symlink, and error rules as `find_unmapped`.
pub fn coverage(repo_root: &Path, anchors: &Anchors) -> Coverage {
    let (_, coverage, _) = inspect(repo_root, anchors);
    coverage
}

/// Computes `find_unmapped` and `coverage` in a single repository walk.
pub fn inspect(repo_root: &Path, anchors: &Anchors) -> (Vec<String>, Coverage, Vec<Problem>) {
    let (rules, mut problems) = load_rules(repo_root);
    let anchored_paths = anchored_path_set(anchors);
    let walk = Walk {
        repo_root,
        rules: &rules,
        anchored_paths: &anchored_paths,
    };
    let mut unmapped = Vec::new();
    let mut coverage = Coverage::default();
    walk.collect_both("", &mut unmapped, &mut coverage, &mut problems, false);
    (unmapped, coverage, problems)
}

/// Lists every non-ignored file with an extension in `CODE_EXTENSIONS` and its line
/// count, using the same walk and ignore rules as `inspect` (symlinks not followed),
/// sorted by repository-relative path.
pub fn code_files(repo_root: &Path) -> (Vec<CodeFile>, Vec<Problem>) {
    let (rules, mut problems) = load_rules(repo_root);
    let anchored_paths = HashSet::new();
    let walk = Walk {
        repo_root,
        rules: &rules,
        anchored_paths: &anchored_paths,
    };
    let mut files = Vec::new();
    walk.collect_code_files("", &mut files, &mut problems);
    files.sort_by(|a, b| a.path.cmp(&b.path));
    (files, problems)
}

fn anchored_path_set(anchors: &Anchors) -> HashSet<&str> {
    anchors
        .procedures
        .values()
        .flatten()
        .map(|source| source.path.as_str())
        .collect()
}

fn count_lines(bytes: &[u8]) -> u64 {
    if bytes.is_empty() {
        return 0;
    }
    let newlines = bytes.iter().filter(|&&b| b == b'\n').count() as u64;
    if bytes.last() == Some(&b'\n') {
        newlines
    } else {
        newlines + 1
    }
}

fn is_code_file(path: &str) -> bool {
    let Some(ext) = Path::new(path).extension().and_then(|e| e.to_str()) else {
        return false;
    };
    CODE_EXTENSIONS
        .iter()
        .any(|candidate| ext.eq_ignore_ascii_case(candidate))
}

struct Walk<'a> {
    repo_root: &'a Path,
    rules: &'a IgnoreRules,
    anchored_paths: &'a HashSet<&'a str>,
}

struct Entry {
    path: String,
    is_dir: bool,
    is_file: bool,
    code_size: Option<u64>,
}

impl Walk<'_> {
    fn collect_code_files(
        &self,
        dir: &str,
        files: &mut Vec<CodeFile>,
        problems: &mut Vec<Problem>,
    ) {
        for entry in self.entries(dir, problems, false) {
            if entry.is_dir {
                self.collect_code_files(&entry.path, files, problems);
            } else if entry.is_file && is_code_file(&entry.path) {
                match fs::read(self.repo_root.join(&entry.path)) {
                    Ok(bytes) => files.push(CodeFile {
                        path: entry.path,
                        lines: count_lines(&bytes),
                    }),
                    Err(error) => problems.push(Problem {
                        file: entry.path,
                        line: 0,
                        message: format!("cannot read: {error}"),
                    }),
                }
            }
        }
    }

    fn collect_both(
        &self,
        dir: &str,
        unmapped: &mut Vec<String>,
        coverage: &mut Coverage,
        problems: &mut Vec<Problem>,
        in_unmapped: bool,
    ) -> bool {
        let mut has_code_file = false;
        for entry in self.entries(dir, problems, true) {
            if entry.is_dir {
                let prefix = format!("{}/", entry.path);
                let has_anchors = self
                    .anchored_paths
                    .iter()
                    .any(|path| path.starts_with(&prefix));
                let sub_has_code_file = self.collect_both(
                    &entry.path,
                    unmapped,
                    coverage,
                    problems,
                    in_unmapped || !has_anchors,
                );
                has_code_file |= sub_has_code_file;
                if !in_unmapped && !has_anchors && sub_has_code_file {
                    unmapped.push(prefix);
                }
            } else if entry.is_file && is_code_file(&entry.path) {
                has_code_file = true;
                if let Some(bytes) = entry.code_size {
                    coverage.total += bytes;
                    if self.anchored_paths.contains(entry.path.as_str()) {
                        coverage.covered += bytes;
                    }
                }
            }
        }
        has_code_file
    }

    fn collect_unmapped(&self, dir: &str, unmapped: &mut Vec<String>, problems: &mut Vec<Problem>) {
        for entry in self.entries(dir, problems, false) {
            if !entry.is_dir {
                continue;
            }
            let prefix = format!("{}/", entry.path);
            if self
                .anchored_paths
                .iter()
                .any(|path| path.starts_with(&prefix))
            {
                self.collect_unmapped(&entry.path, unmapped, problems);
            } else if self.contains_code_file(&entry.path, problems) {
                unmapped.push(prefix);
            }
        }
    }

    fn contains_code_file(&self, dir: &str, problems: &mut Vec<Problem>) -> bool {
        self.entries(dir, problems, false).iter().any(|entry| {
            if entry.is_dir {
                self.contains_code_file(&entry.path, problems)
            } else {
                entry.is_file && is_code_file(&entry.path)
            }
        })
    }

    /// Non-ignored children of `dir` (`""` is the root), sorted by name. Entries that
    /// cannot be read are reported and skipped.
    fn entries(&self, dir: &str, problems: &mut Vec<Problem>, measure_code: bool) -> Vec<Entry> {
        let display_path = if dir.is_empty() {
            "./".to_string()
        } else {
            format!("{dir}/")
        };
        let mut report = |error: io::Error| {
            problems.push(Problem {
                file: display_path.clone(),
                line: 0,
                message: format!("cannot read: {error}"),
            });
        };
        let read_dir = match fs::read_dir(self.repo_root.join(dir)) {
            Ok(read_dir) => read_dir,
            Err(error) => {
                report(error);
                return Vec::new();
            }
        };
        let mut items = Vec::new();
        for entry in read_dir {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    report(error);
                    continue;
                }
            };
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(error) => {
                    report(error);
                    continue;
                }
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if dir.is_empty() {
                name
            } else {
                format!("{dir}/{name}")
            };
            let is_dir = file_type.is_dir();
            let is_file = file_type.is_file();
            if self.rules.is_ignored(&path, is_dir) {
                continue;
            }
            let code_size = if measure_code && is_file && is_code_file(&path) {
                match entry.metadata() {
                    Ok(metadata) => Some(metadata.len()),
                    Err(error) => {
                        report(error);
                        None
                    }
                }
            } else {
                None
            };
            items.push(Entry {
                path,
                is_dir,
                is_file,
                code_size,
            });
        }
        items.sort_by(|a, b| a.path.cmp(&b.path));
        items
    }
}
