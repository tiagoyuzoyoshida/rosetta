use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use serde::Serialize;

use super::file::{
    is_repository_relative, parse_anchors, Anchors, Source, ANCHORS_PATH, ANCHORS_VERSION,
};
use super::span::{hash_span, LineSpan};

const LOCK_PATH: &str = ".rosetta/anchors.lock";
const LOCK_STALE_AGE: Duration = Duration::from_secs(30);
const LOCK_RETRY_DELAY: Duration = Duration::from_millis(50);
const LOCK_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteError {
    Locked,
    Unreadable(String),
    Span { path: String, detail: String },
    Io(String),
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WriteError::Locked => write!(f, "timed out waiting for {LOCK_PATH}"),
            WriteError::Unreadable(detail) => write!(f, "{detail}"),
            WriteError::Span { path, detail } => write!(f, "{path}: {detail}"),
            WriteError::Io(detail) => write!(f, "{detail}"),
        }
    }
}

impl std::error::Error for WriteError {}

#[derive(Serialize)]
struct WriteFile<'a> {
    version: u32,
    procedures: BTreeMap<&'a str, WriteProcedure<'a>>,
}

#[derive(Serialize)]
struct WriteProcedure<'a> {
    sources: Vec<WriteSource<'a>>,
}

#[derive(Serialize)]
struct WriteSource<'a> {
    path: &'a str,
    start_line: usize,
    end_line: usize,
    sha256: &'a str,
}

struct LockGuard {
    path: PathBuf,
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn acquire_lock(lock_path: &Path) -> Result<LockGuard, WriteError> {
    let start = Instant::now();
    loop {
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(lock_path)
        {
            Ok(_file) => {
                return Ok(LockGuard {
                    path: lock_path.to_path_buf(),
                });
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                if is_stale_lock(lock_path) {
                    let _ = fs::remove_file(lock_path);
                    continue;
                }
                if start.elapsed() >= LOCK_TIMEOUT {
                    return Err(WriteError::Locked);
                }
                thread::sleep(LOCK_RETRY_DELAY);
            }
            Err(error) => return Err(WriteError::Io(error.to_string())),
        }
    }
}

fn is_stale_lock(lock_path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(lock_path) else {
        return false;
    };
    let Ok(modified) = metadata.modified() else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .is_ok_and(|age| age > LOCK_STALE_AGE)
}

fn read_existing_anchors(anchors_path: &Path) -> Result<Anchors, WriteError> {
    match fs::read_to_string(anchors_path) {
        Ok(json) => {
            let (anchors, problems) = parse_anchors(&json);
            if !problems.is_empty() {
                let detail = problems
                    .into_iter()
                    .map(|p| p.message)
                    .collect::<Vec<_>>()
                    .join("; ");
                return Err(WriteError::Unreadable(detail));
            }
            Ok(anchors)
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Anchors::default()),
        Err(error) => Err(WriteError::Unreadable(error.to_string())),
    }
}

/// Sets or removes `id`'s sources in `.rosetta/anchors.json` under `.rosetta/anchors.lock`.
/// Returns the sources written (empty when `sources` is `None`).
pub fn set_sources(
    repo_root: &Path,
    id: &str,
    sources: Option<Vec<(String, LineSpan)>>,
) -> Result<Vec<Source>, WriteError> {
    let _guard = acquire_lock(&repo_root.join(LOCK_PATH))?;

    let anchors_path = repo_root.join(ANCHORS_PATH);
    let mut anchors = read_existing_anchors(&anchors_path)?;

    let written = match sources {
        Some(spans) => {
            let mut next = Vec::with_capacity(spans.len());
            for (path, span) in spans {
                if !is_repository_relative(&path) {
                    return Err(WriteError::Span {
                        path,
                        detail: "path must be repository-relative".to_string(),
                    });
                }
                let sha256 =
                    hash_span(repo_root, &path, span).map_err(|reason| WriteError::Span {
                        path: path.clone(),
                        detail: reason.to_string(),
                    })?;
                next.push(Source { path, span, sha256 });
            }
            anchors.procedures.insert(id.to_string(), next.clone());
            next
        }
        None => {
            anchors.procedures.remove(id);
            Vec::new()
        }
    };

    let procedures = anchors
        .procedures
        .iter()
        .map(|(proc_id, proc_sources)| {
            let sources = proc_sources
                .iter()
                .map(|src| WriteSource {
                    path: &src.path,
                    start_line: src.span.start_line(),
                    end_line: src.span.end_line(),
                    sha256: &src.sha256,
                })
                .collect();
            (proc_id.as_str(), WriteProcedure { sources })
        })
        .collect();

    let payload = WriteFile {
        version: ANCHORS_VERSION,
        procedures,
    };
    let mut json = serde_json::to_string_pretty(&payload)
        .map_err(|error| WriteError::Io(error.to_string()))?;
    json.push('\n');

    let tmp_path = repo_root
        .join(".rosetta")
        .join(format!("anchors.json.tmp-{}", std::process::id()));
    if let Err(error) = fs::write(&tmp_path, json.as_bytes()) {
        let _ = fs::remove_file(&tmp_path);
        return Err(WriteError::Io(error.to_string()));
    }
    if let Err(error) = fs::rename(&tmp_path, &anchors_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(WriteError::Io(error.to_string()));
    }

    Ok(written)
}
