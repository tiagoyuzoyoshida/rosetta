pub mod area;
pub mod plan;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use sha2::{Digest, Sha256};

pub use area::{area_failures, AreaFailure};
pub use plan::{plan_problems, worker_prompt};

/// Path to the survey marker in `temp_root` for `repo_root`, or `None` if `repo_root` cannot be canonicalized.
pub fn survey_marker(repo_root: &Path, temp_root: &Path) -> Option<PathBuf> {
    let canonical = fs::canonicalize(repo_root).ok()?;
    let digest = Sha256::digest(canonical.to_string_lossy().as_bytes());
    let mut hex = String::with_capacity(12);
    for byte in &digest[..6] {
        let _ = write!(hex, "{byte:02x}");
    }
    Some(temp_root.join(format!("rosetta-survey-{hex}")))
}

/// Reads a survey marker's modified time and surveyed line count, or `None` if missing or malformed.
pub fn read_survey_marker(path: &Path) -> Option<(SystemTime, u64)> {
    let metadata = fs::metadata(path).ok()?;
    let modified = metadata.modified().ok()?;
    let content = fs::read_to_string(path).ok()?;
    let lines = content.trim().parse::<u64>().ok()?;
    Some((modified, lines))
}
