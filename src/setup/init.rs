use std::fs;
use std::io;
use std::path::Path;

use crate::assets::DEFAULT_ROSETTAIGNORE;

pub const TEMPLATE_NAME: &str = "<System name>";
const SYSTEM_TEMPLATE_BODY: &str = "<Coding agent: run the command `rosetta spec` first. It prints your instructions for writing this map. Then replace this paragraph with what the system is, in its domain's standard terms, and name its areas.>";
const EMPTY_ANCHORS: &str = "{\n  \"version\": 5,\n  \"procedures\": {}\n}\n";

/// Creates `<repo_root>/.rosetta/` with `system.md` (a template), empty `areas/` and `data/`,
/// `anchors.json` (version 5, no procedures), and `.rosettaignore` (the default rules).
/// Fails with `ErrorKind::AlreadyExists` when `.rosetta/` exists; writes nothing then.
pub fn init(repo_root: &Path) -> io::Result<()> {
    let rosetta_dir = repo_root.join(".rosetta");
    fs::create_dir(&rosetta_dir)?;
    fs::create_dir(rosetta_dir.join("areas"))?;
    fs::create_dir(rosetta_dir.join("data"))?;
    let system_template = format!("# {TEMPLATE_NAME}\n\n{SYSTEM_TEMPLATE_BODY}\n");
    fs::write(rosetta_dir.join("system.md"), system_template)?;
    fs::write(rosetta_dir.join("anchors.json"), EMPTY_ANCHORS)?;
    fs::write(rosetta_dir.join(".rosettaignore"), DEFAULT_ROSETTAIGNORE)?;
    Ok(())
}
