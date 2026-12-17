use std::fs;

use rosetta::anchor::{load_rules, IgnoreRules, Problem, IGNORE_PATH};
use tempfile::TempDir;

fn rules(text: &str) -> IgnoreRules {
    IgnoreRules::parse(text).unwrap()
}

#[test]
fn default_rules_ignore_listed_entries() {
    let rules = rules(include_str!("../assets/default.rosettaignore"));
    assert!(rules.is_ignored("target", true));
    assert!(rules.is_ignored("node_modules", true));
    assert!(rules.is_ignored("Cargo.lock", false));
    assert!(rules.is_ignored("web/a.css", false));
    assert!(!rules.is_ignored("src", true));
    assert!(!rules.is_ignored("src/main.rs", false));
}

#[test]
fn dir_only_pattern_skips_files() {
    let rules = rules("build/\n");
    assert!(rules.is_ignored("build", true));
    assert!(!rules.is_ignored("build", false));
}

#[test]
fn basename_pattern_matches_at_any_depth() {
    assert!(rules("*.css\n").is_ignored("a/b/c.css", false));
}

#[test]
fn slash_pattern_is_anchored_to_root() {
    let inner = rules("docs/gen\n");
    assert!(inner.is_ignored("docs/gen", true));
    assert!(!inner.is_ignored("x/docs/gen", true));
    let leading = rules("/vendor\n");
    assert!(leading.is_ignored("vendor", true));
    assert!(!leading.is_ignored("a/vendor", true));
}

#[test]
fn star_does_not_cross_slash() {
    let rules = rules("src/*.rs\n");
    assert!(rules.is_ignored("src/a.rs", false));
    assert!(!rules.is_ignored("src/a/b.rs", false));
}

#[test]
fn question_mark_matches_one_char() {
    let rules = rules("?.md\n");
    assert!(rules.is_ignored("a.md", false));
    assert!(!rules.is_ignored("ab.md", false));
}

#[test]
fn comments_and_blank_lines_are_skipped() {
    let rules = rules("# note\n\n   \nbuild/\n");
    assert!(rules.is_ignored("build", true));
    assert!(!rules.is_ignored("# note", false));
}

#[test]
fn negation_is_rejected() {
    let error = IgnoreRules::parse("# c\n!keep\n").unwrap_err();
    assert_eq!(error.line, 2);
    assert_eq!(
        error.to_string(),
        ".rosettaignore line 2: negation patterns are not supported"
    );
}

#[test]
fn double_star_is_rejected() {
    let error = IgnoreRules::parse("a/**/b\n").unwrap_err();
    assert_eq!(error.line, 1);
    assert_eq!(error.message, "** patterns are not supported");
}

#[test]
fn empty_pattern_is_rejected() {
    let error = IgnoreRules::parse("/\n").unwrap_err();
    assert_eq!(error.line, 1);
    assert_eq!(error.message, "empty pattern");
}

const DEFAULT_RULES: &str = include_str!("../assets/default.rosettaignore");

fn write_ignore(dir: &TempDir, text: &str) {
    let path = dir.path().join(IGNORE_PATH);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn default_rules_parse() {
    assert!(IgnoreRules::parse(DEFAULT_RULES).is_ok());
}

#[test]
fn load_rules_uses_default_without_file() {
    let dir = TempDir::new().unwrap();
    let (loaded, problems) = load_rules(dir.path());
    assert_eq!(loaded, rules(DEFAULT_RULES));
    assert!(problems.is_empty());
}

#[test]
fn load_rules_reads_repo_file() {
    let dir = TempDir::new().unwrap();
    write_ignore(&dir, "build/\n");
    let (loaded, problems) = load_rules(dir.path());
    assert_eq!(loaded, rules("build/\n"));
    assert!(problems.is_empty());
}

#[test]
fn invalid_rosettaignore_is_a_problem_and_uses_default() {
    let dir = TempDir::new().unwrap();
    write_ignore(&dir, "# c\n!keep\n");
    let (loaded, problems) = load_rules(dir.path());
    assert_eq!(loaded, rules(DEFAULT_RULES));
    assert_eq!(
        problems,
        vec![Problem {
            file: IGNORE_PATH.to_string(),
            line: 2,
            message: "negation patterns are not supported".to_string(),
        }]
    );
}

#[test]
fn unreadable_rosettaignore_is_a_problem_and_uses_default() {
    let dir = TempDir::new().unwrap();
    fs::create_dir_all(dir.path().join(IGNORE_PATH)).unwrap();
    let (loaded, problems) = load_rules(dir.path());
    assert_eq!(loaded, rules(DEFAULT_RULES));
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].line, 0);
    assert!(problems[0].message.starts_with("cannot read: "));
}
