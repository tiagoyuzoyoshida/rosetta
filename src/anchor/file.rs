use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde::Deserialize;

use super::span::LineSpan;
use super::Problem;

pub const ANCHORS_PATH: &str = ".rosetta/anchors.json";
pub const ANCHORS_VERSION: u32 = 5;

const SHA256_HEX_LEN: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Anchors {
    pub procedures: BTreeMap<String, Vec<Source>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub path: String,
    pub span: LineSpan,
    pub sha256: String,
}

#[derive(Deserialize)]
struct VersionOnly {
    version: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    #[serde(rename = "version")]
    _version: u32,
    procedures: BTreeMap<String, RawProcedure>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawProcedure {
    sources: Vec<RawSource>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSource {
    path: String,
    start_line: usize,
    end_line: usize,
    sha256: String,
}

/// Reads `<repo_root>/.rosetta/anchors.json`. Never fails: every problem is returned,
/// with the anchors that could still be read.
pub fn read_anchors(repo_root: &Path) -> (Anchors, Vec<Problem>) {
    match fs::read_to_string(repo_root.join(ANCHORS_PATH)) {
        Ok(json) => parse_anchors(&json),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            (Anchors::default(), vec![problem(0, "missing anchors.json")])
        }
        Err(error) => (
            Anchors::default(),
            vec![problem(0, format!("cannot read: {error}"))],
        ),
    }
}

/// Parses anchors.json text. Never fails, as `read_anchors`.
pub fn parse_anchors(json: &str) -> (Anchors, Vec<Problem>) {
    let invalid = |error: serde_json::Error| {
        (
            Anchors::default(),
            vec![problem(
                error.line(),
                format!("invalid anchors.json: {error}"),
            )],
        )
    };
    let version = match serde_json::from_str::<VersionOnly>(json) {
        Ok(VersionOnly { version }) => version,
        Err(error) => return invalid(error),
    };
    if version != ANCHORS_VERSION {
        let message = if version == 4 {
            format!(
                "unsupported anchors.json version {version}; expected {ANCHORS_VERSION} — remap with the current skill"
            )
        } else {
            format!("unsupported anchors.json version {version}; expected {ANCHORS_VERSION}")
        };
        return (Anchors::default(), vec![problem(0, message)]);
    }
    let raw = match serde_json::from_str::<RawFile>(json) {
        Ok(raw) => raw,
        Err(error) => return invalid(error),
    };
    let mut problems = Vec::new();
    let mut anchors = Anchors::default();
    for (id, procedure) in raw.procedures {
        let mut sources = Vec::new();
        for raw_source in procedure.sources {
            match validate_source(raw_source) {
                Ok(source) => sources.push(source),
                Err(message) => problems.push(problem(0, format!("{id}: {message}"))),
            }
        }
        anchors.procedures.insert(id, sources);
    }
    (anchors, problems)
}

fn validate_source(raw: RawSource) -> Result<Source, String> {
    let span = LineSpan::new(raw.start_line, raw.end_line).map_err(|error| error.to_string())?;
    if !is_sha256_hex(&raw.sha256) {
        return Err("sha256 must be 64 lowercase hex characters".to_string());
    }
    if !is_repository_relative(&raw.path) {
        return Err("path must be repository-relative".to_string());
    }
    Ok(Source {
        path: raw.path,
        span,
        sha256: raw.sha256,
    })
}

fn is_sha256_hex(text: &str) -> bool {
    text.len() == SHA256_HEX_LEN
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub(super) fn is_repository_relative(path: &str) -> bool {
    !path.is_empty() && !path.starts_with('/') && !path.split('/').any(|part| part == "..")
}

fn problem(line: usize, message: impl Into<String>) -> Problem {
    Problem {
        file: ANCHORS_PATH.to_string(),
        line,
        message: message.into(),
    }
}
