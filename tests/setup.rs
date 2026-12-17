use std::fs;

use rosetta::setup::init;
use tempfile::TempDir;

const DEFAULT_ROSETTAIGNORE: &str = include_str!("../assets/default.rosettaignore");

#[test]
fn init_creates_layout() {
    let repo = TempDir::new().unwrap();
    init(repo.path()).unwrap();
    let rosetta = repo.path().join(".rosetta");
    assert_eq!(
        fs::read_to_string(rosetta.join("system.md")).unwrap(),
        "# <System name>\n\n<Coding agent: run the command `rosetta spec` first. It prints your instructions for writing this map. Then replace this paragraph with what the system is, in its domain's standard terms, and name its areas.>\n"
    );
    assert_eq!(
        fs::read_to_string(rosetta.join("anchors.json")).unwrap(),
        "{\n  \"version\": 5,\n  \"procedures\": {}\n}\n"
    );
    assert_eq!(
        fs::read_to_string(rosetta.join(".rosettaignore")).unwrap(),
        DEFAULT_ROSETTAIGNORE
    );
    assert!(rosetta.join("areas").is_dir());
    assert!(rosetta.join("data").is_dir());
    assert_eq!(fs::read_dir(rosetta.join("data")).unwrap().count(), 0);
}

#[test]
fn init_fails_when_rosetta_exists_and_writes_nothing() {
    let repo = TempDir::new().unwrap();
    fs::create_dir(repo.path().join(".rosetta")).unwrap();
    let error = init(repo.path()).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(
        fs::read_dir(repo.path().join(".rosetta")).unwrap().count(),
        0
    );
}
