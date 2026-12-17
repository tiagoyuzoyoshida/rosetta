use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use crate::anchor::{code_files, CodeFile};

const ONE_AGENT_LINES: u64 = 4_000;
const LINES_PER_WORKER: u64 = 3_000;
const MAX_WORKERS: u64 = 8;
const SCOUT_LINES: u64 = 60_000;

const MANIFESTS: &[&str] = &[
    "Cargo.toml",
    "package.json",
    "pyproject.toml",
    "setup.py",
    "requirements.txt",
    "go.mod",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "Gemfile",
    "composer.json",
    "mix.exs",
    "CMakeLists.txt",
    "Makefile",
    "Package.swift",
    "pubspec.yaml",
];

/// Summarizes a repository's code size, languages, manifests, README, major
/// directories, and mapping plan size. Works with or without `.rosetta/`.
pub fn survey(repo_root: &Path) -> String {
    survey_report(repo_root).0
}

/// Summarizes a repository like `survey` and also returns the surveyed line count.
pub fn survey_report(repo_root: &Path) -> (String, u64) {
    let (files, problems) = code_files(repo_root);
    let total_lines: u64 = files.iter().map(|file| file.lines).sum();
    let file_count = files.len() as u64;

    let line_word = if total_lines == 1 { "line" } else { "lines" };
    let file_word = if file_count == 1 { "file" } else { "files" };
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Code: {} {line_word} in {} {file_word}, outside .rosettaignore.",
        format_thousands(total_lines),
        format_thousands(file_count)
    );

    let languages = language_shares(&files, total_lines);
    if !languages.is_empty() {
        let formatted: Vec<String> = languages
            .iter()
            .map(|(name, pct)| format!("{name} {pct}%"))
            .collect();
        let _ = writeln!(out, "Languages: {}", formatted.join(", "));
    }

    let manifests = find_manifests(repo_root);
    if manifests.is_empty() {
        let _ = writeln!(out, "Manifests: none");
    } else {
        let _ = writeln!(out, "Manifests: {}", manifests.join(", "));
    }

    match find_readme(repo_root) {
        Some(readme) => {
            let _ = writeln!(out, "README: {readme}");
        }
        None => {
            let _ = writeln!(out, "README: none");
        }
    }

    let dirs = directory_rows(&files, total_lines);
    if !dirs.is_empty() {
        out.push('\n');
        let _ = writeln!(out, "Directories:");
        let max_left = dirs
            .iter()
            .map(|row| row.indent + row.path.len())
            .max()
            .unwrap_or(0);
        let max_right = dirs
            .iter()
            .map(|row| row.lines_str.len())
            .max()
            .unwrap_or(0);
        let width = max_left + 2 + max_right;
        for row in dirs {
            let pad = width - (row.indent + row.path.len() + row.lines_str.len());
            let _ = writeln!(
                out,
                "{}{}{}{}",
                " ".repeat(row.indent),
                row.path,
                " ".repeat(pad),
                row.lines_str
            );
        }
    }

    out.push('\n');
    let _ = writeln!(out, "Plan: {}", plan_sentence(total_lines));

    for problem in problems {
        let _ = writeln!(
            out,
            "{}:{}: {}",
            problem.file, problem.line, problem.message
        );
    }

    (out, total_lines)
}

fn format_thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (digits.len() - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn language_shares(files: &[CodeFile], total_lines: u64) -> Vec<(&'static str, u64)> {
    if total_lines == 0 {
        return Vec::new();
    }
    let mut by_lang: BTreeMap<&'static str, u64> = BTreeMap::new();
    for file in files {
        if let Some(lang) = language_for_path(&file.path) {
            *by_lang.entry(lang).or_insert(0) += file.lines;
        }
    }
    let mut shares: Vec<(&'static str, u64)> = by_lang
        .into_iter()
        .filter_map(|(lang, lines)| {
            let pct = (u128::from(lines) * 100 / u128::from(total_lines)) as u64;
            (pct >= 1).then_some((lang, pct))
        })
        .collect();
    shares.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    shares
}

fn language_for_path(path: &str) -> Option<&'static str> {
    let ext = Path::new(path).extension()?.to_str()?;
    match ext.to_ascii_lowercase().as_str() {
        "rs" => Some("Rust"),
        "py" => Some("Python"),
        "js" | "mjs" | "cjs" | "jsx" => Some("JavaScript"),
        "ts" | "tsx" => Some("TypeScript"),
        "go" => Some("Go"),
        "java" => Some("Java"),
        "kt" | "kts" => Some("Kotlin"),
        "scala" => Some("Scala"),
        "c" | "h" => Some("C"),
        "cc" | "cpp" | "cxx" | "hpp" | "hh" => Some("C++"),
        "cs" => Some("C#"),
        "fs" => Some("F#"),
        "rb" => Some("Ruby"),
        "php" => Some("PHP"),
        "swift" => Some("Swift"),
        "m" | "mm" => Some("Objective-C"),
        "dart" => Some("Dart"),
        "lua" => Some("Lua"),
        "ex" | "exs" => Some("Elixir"),
        "erl" | "hrl" => Some("Erlang"),
        "hs" => Some("Haskell"),
        "ml" | "mli" => Some("OCaml"),
        "clj" | "cljs" => Some("Clojure"),
        "elm" => Some("Elm"),
        "jl" => Some("Julia"),
        "r" => Some("R"),
        "zig" => Some("Zig"),
        "nim" => Some("Nim"),
        "sh" | "bash" | "zsh" => Some("Shell"),
        "ps1" => Some("PowerShell"),
        "pl" | "pm" => Some("Perl"),
        "vue" => Some("Vue"),
        "svelte" => Some("Svelte"),
        "sql" => Some("SQL"),
        "sol" => Some("Solidity"),
        _ => None,
    }
}

fn find_manifests(repo_root: &Path) -> Vec<&'static str> {
    MANIFESTS
        .iter()
        .copied()
        .filter(|name| repo_root.join(name).is_file())
        .collect()
}

fn find_readme(repo_root: &Path) -> Option<String> {
    let entries = fs::read_dir(repo_root).ok()?;
    let mut candidates = Vec::new();
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.len() >= 6 && name[..6].eq_ignore_ascii_case("readme") {
            candidates.push(name);
        }
    }
    candidates.sort();
    candidates.into_iter().next()
}

struct DirRow {
    indent: usize,
    path: String,
    lines_str: String,
}

fn directory_rows(files: &[CodeFile], total_lines: u64) -> Vec<DirRow> {
    if total_lines == 0 {
        return Vec::new();
    }
    let mut by_dir: BTreeMap<String, (usize, u64)> = BTreeMap::new();
    for file in files {
        let parts: Vec<&str> = file.path.split('/').collect();
        let dir_depth = parts.len().saturating_sub(1).min(3);
        for depth in 1..=dir_depth {
            let dir_path = format!("{}/", parts[..depth].join("/"));
            let entry = by_dir.entry(dir_path).or_insert((depth, 0));
            entry.1 += file.lines;
        }
    }
    by_dir
        .into_iter()
        .filter_map(|(path, (depth, lines))| {
            let keeps = u128::from(lines) * 100 >= u128::from(total_lines) * 2;
            keeps.then(|| DirRow {
                indent: 2 * depth,
                path,
                lines_str: format_thousands(lines),
            })
        })
        .collect()
}

fn plan_sentence(total_lines: u64) -> String {
    if total_lines < ONE_AGENT_LINES {
        return "map it yourself, following the same phases.".to_string();
    }
    let workers = total_lines.div_ceil(LINES_PER_WORKER).clamp(2, MAX_WORKERS);
    let mut sentence = format!("map it with {workers} workers.");
    if total_lines > SCOUT_LINES {
        sentence.push_str(
            " Send one read-only scout per top-level directory listed above before planning.",
        );
    }
    sentence
}
