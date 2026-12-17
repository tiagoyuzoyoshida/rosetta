use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::anchor::Problem;
use crate::assets::DEFAULT_ROSETTAIGNORE;

pub const IGNORE_PATH: &str = ".rosetta/.rosettaignore";

/// Parsed `.rosettaignore` rules.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IgnoreRules {
    patterns: Vec<Pattern>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Pattern {
    glob: Vec<char>,
    dir_only: bool,
    whole_path: bool,
}

/// A rejected `.rosettaignore` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IgnoreError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for IgnoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, ".rosettaignore line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for IgnoreError {}

impl IgnoreRules {
    /// Parses `.rosettaignore` text: one glob per line, `#` comments, a trailing
    /// `/` for directories only, a leading `/` to anchor at the root. `*` and `?`
    /// do not cross `/`. Fails on `!` and `**` patterns and on an empty pattern.
    pub fn parse(text: &str) -> Result<IgnoreRules, IgnoreError> {
        let mut patterns = Vec::new();
        for (index, raw_line) in text.lines().enumerate() {
            let line = index + 1;
            let reject = |message: &str| IgnoreError {
                line,
                message: message.to_string(),
            };
            let mut pattern = raw_line.trim();
            if pattern.is_empty() || pattern.starts_with('#') {
                continue;
            }
            if pattern.starts_with('!') {
                return Err(reject("negation patterns are not supported"));
            }
            if pattern.contains("**") {
                return Err(reject("** patterns are not supported"));
            }
            let dir_only = pattern.ends_with('/');
            if dir_only {
                pattern = &pattern[..pattern.len() - 1];
            }
            let anchored = pattern.starts_with('/');
            if anchored {
                pattern = &pattern[1..];
            }
            if pattern.is_empty() {
                return Err(reject("empty pattern"));
            }
            patterns.push(Pattern {
                glob: pattern.chars().collect(),
                dir_only,
                whole_path: anchored || pattern.contains('/'),
            });
        }
        Ok(IgnoreRules { patterns })
    }

    /// `relative_path` uses `/` separators, without leading or trailing `/`.
    /// Matches this path only: callers do not descend into ignored directories.
    pub fn is_ignored(&self, relative_path: &str, is_dir: bool) -> bool {
        let basename = relative_path.rsplit('/').next().unwrap_or(relative_path);
        self.patterns.iter().any(|pattern| {
            if pattern.dir_only && !is_dir {
                return false;
            }
            let target = if pattern.whole_path {
                relative_path
            } else {
                basename
            };
            glob_matches(&pattern.glob, &target.chars().collect::<Vec<_>>())
        })
    }
}

/// The rules of `.rosetta/.rosettaignore`, or of the embedded default when the file is
/// missing. When the file is unreadable or invalid, the problem is returned and the
/// default rules are used.
pub fn load_rules(repo_root: &Path) -> (IgnoreRules, Vec<Problem>) {
    let problem = |line: usize, message: String| Problem {
        file: IGNORE_PATH.to_string(),
        line,
        message,
    };
    match fs::read_to_string(repo_root.join(IGNORE_PATH)) {
        Ok(text) => match IgnoreRules::parse(&text) {
            Ok(rules) => (rules, Vec::new()),
            Err(error) => (default_rules(), vec![problem(error.line, error.message)]),
        },
        Err(error) if error.kind() == ErrorKind::NotFound => (default_rules(), Vec::new()),
        Err(error) => (
            default_rules(),
            vec![problem(0, format!("cannot read: {error}"))],
        ),
    }
}

fn default_rules() -> IgnoreRules {
    IgnoreRules::parse(DEFAULT_ROSETTAIGNORE).unwrap_or_default()
}

fn glob_matches(glob: &[char], text: &[char]) -> bool {
    match glob.split_first() {
        None => text.is_empty(),
        Some(('*', rest)) => {
            let run = text.iter().take_while(|&&c| c != '/').count();
            (0..=run).any(|skip| glob_matches(rest, &text[skip..]))
        }
        Some(('?', rest)) => match text.split_first() {
            Some((&c, text_rest)) if c != '/' => glob_matches(rest, text_rest),
            _ => false,
        },
        Some((&literal, rest)) => match text.split_first() {
            Some((&c, text_rest)) if c == literal => glob_matches(rest, text_rest),
            _ => false,
        },
    }
}
