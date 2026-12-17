use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use rosetta::map::{load, load_files, LoadError, Map, Problem};
use tempfile::TempDir;

const SYSTEM: &str = "# Shop\n\nSells things.\n";

fn node(name: &str, procedure: Option<&str>) -> String {
    let mut text = format!("# {name}\n\nBody.\n");
    if let Some(procedure) = procedure {
        text.push_str(&format!("\n## {procedure}\n\nSummary.\n\n1. Do it.\n"));
    }
    text
}

fn write(dir: &Path, relative: &str, content: &[u8]) {
    let path = dir.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn initialized() -> TempDir {
    let dir = TempDir::new().unwrap();
    write(dir.path(), ".rosetta/system.md", SYSTEM.as_bytes());
    dir
}

fn write_area(dir: &Path, relative: &str, name: &str, procedure: Option<&str>) {
    write(
        dir,
        &format!(".rosetta/areas/{relative}"),
        node(name, procedure).as_bytes(),
    );
}

fn write_entry_area(dir: &Path, relative: &str, name: &str, entry: &str) {
    let text = format!("# {name}\n\nBody.\n\n## {entry}\n\nWhen started, do it.\n\n1. Do it.\n");
    write(dir, &format!(".rosetta/areas/{relative}"), text.as_bytes());
}

/// The map's problems without the I12 check that parents name their children,
/// which these layout tests do not write prose for.
fn layout_problems(map: &Map) -> Vec<Problem> {
    map.problems
        .iter()
        .filter(|problem| !problem.message.starts_with("prose does not name child"))
        .cloned()
        .collect()
}

fn problem(file: &str, line: usize, message: &str) -> Problem {
    Problem {
        file: file.to_string(),
        line,
        message: message.to_string(),
    }
}

#[test]
fn load_fails_without_rosetta_dir() {
    let dir = TempDir::new().unwrap();
    assert!(matches!(load(dir.path()), Err(LoadError::NotInitialized)));
}

#[test]
fn load_without_areas_dir_has_no_areas_and_reports_no_areas_problem() {
    let map = load(initialized().path()).unwrap();
    assert_eq!(map.system.unwrap().name, "Shop");
    assert!(map.areas.is_empty());
    assert_eq!(
        map.problems,
        vec![problem(
            ".rosetta/system.md",
            1,
            "the system has no areas; write an area for each part of the system"
        )]
    );
}

#[test]
fn load_builds_nested_tree_in_file_name_order() {
    let dir = initialized();
    write_entry_area(dir.path(), "b.md", "B", "Go");
    write_area(dir.path(), "a.md", "A", None);
    write_entry_area(dir.path(), "a/y.md", "Y", "Go");
    write_entry_area(dir.path(), "a/x.md", "X", "Go");
    let map = load(dir.path()).unwrap();
    assert!(layout_problems(&map).is_empty());
    let ids: Vec<&str> = map.areas.iter().map(|area| area.id.as_str()).collect();
    assert_eq!(ids, vec!["a", "b"]);
    let sub_ids: Vec<&str> = map.areas[0]
        .areas
        .iter()
        .map(|area| area.id.as_str())
        .collect();
    assert_eq!(sub_ids, vec!["a/x", "a/y"]);
    assert_eq!(map.areas[0].areas[0].file, ".rosetta/areas/a/x.md");
    assert_eq!(map.areas[0].areas[0].name, "X");
}

#[test]
fn procedure_ids_are_sorted_and_prefixed() {
    let dir = initialized();
    write_area(dir.path(), "b.md", "B", Some("Zed op"));
    write_area(dir.path(), "a.md", "A", Some("First"));
    write_area(dir.path(), "a/x.md", "X", Some("Deep one"));
    let ids: Vec<String> = load(dir.path())
        .unwrap()
        .procedure_ids()
        .into_iter()
        .collect();
    assert_eq!(ids, vec!["a/first", "a/x/deep-one", "b/zed-op"]);
}

#[test]
fn missing_system_is_a_problem() {
    let dir = TempDir::new().unwrap();
    fs::create_dir(dir.path().join(".rosetta")).unwrap();
    let map = load(dir.path()).unwrap();
    assert_eq!(map.system, None);
    assert_eq!(
        map.problems,
        vec![problem(".rosetta/system.md", 0, "missing system.md")]
    );
}

#[test]
fn bad_file_name_is_a_problem() {
    let dir = initialized();
    write_area(dir.path(), "Trainer.md", "T", None);
    write_area(dir.path(), "Big/x.md", "X", None);
    write_entry_area(dir.path(), "ok.md", "Ok", "Go");
    let map = load(dir.path()).unwrap();
    let message = "name must be lowercase letters, digits, and \"-\"";
    assert_eq!(
        layout_problems(&map),
        vec![
            problem(".rosetta/areas/Big", 0, message),
            problem(".rosetta/areas/Trainer.md", 0, message),
        ]
    );
    assert_eq!(map.areas.len(), 1);
}

#[test]
fn empty_area_file_is_a_problem_and_drops_its_sub_areas() {
    let dir = initialized();
    write(dir.path(), ".rosetta/areas/a.md", b"");
    write_area(dir.path(), "a/x.md", "X", None);
    let map = load(dir.path()).unwrap();
    assert!(map.areas.is_empty());
    assert_eq!(
        map.problems,
        vec![
            problem(".rosetta/areas/a.md", 0, "expected \"# <name>\" first"),
            problem(
                ".rosetta/system.md",
                1,
                "the system has no areas; write an area for each part of the system"
            ),
        ]
    );
}

#[test]
fn sub_area_dir_without_parent_is_a_problem() {
    let dir = initialized();
    write_area(dir.path(), "orphan/x.md", "X", None);
    let map = load(dir.path()).unwrap();
    assert_eq!(
        map.problems,
        vec![
            problem(
                ".rosetta/areas/orphan/",
                0,
                "sub-areas need a parent file orphan.md"
            ),
            problem(
                ".rosetta/system.md",
                1,
                "the system has no areas; write an area for each part of the system"
            ),
        ]
    );
    assert!(map.areas.is_empty());
}

#[test]
fn non_utf8_file_is_a_problem() {
    let dir = initialized();
    write(dir.path(), ".rosetta/areas/bad.md", &[0xff, 0xfe, 0x00]);
    let map = load(dir.path()).unwrap();
    assert_eq!(map.problems.len(), 2);
    assert_eq!(map.problems[0].file, ".rosetta/areas/bad.md");
    assert_eq!(map.problems[0].line, 0);
    assert!(map.problems[0].message.starts_with("cannot read: "));
    assert_eq!(
        map.problems[1],
        problem(
            ".rosetta/system.md",
            1,
            "the system has no areas; write an area for each part of the system"
        )
    );
    assert!(map.areas.is_empty());
}

#[test]
fn non_md_files_are_ignored() {
    let dir = initialized();
    write(dir.path(), ".rosetta/areas/notes.txt", b"ignored");
    write(dir.path(), ".rosetta/areas/Notes.TXT", b"ignored");
    write_entry_area(dir.path(), "a.md", "A", "Go");
    let map = load(dir.path()).unwrap();
    assert!(layout_problems(&map).is_empty());
    assert_eq!(map.areas.len(), 1);
}

#[test]
fn problems_are_sorted_by_file_then_line() {
    let dir = initialized();
    write(dir.path(), ".rosetta/system.md", b"# S\n");
    write(
        dir.path(),
        ".rosetta/areas/b.md",
        b"# B\n\nOp is the body.\n\n## Op\n",
    );
    write(dir.path(), ".rosetta/areas/a.md", b"# A\n");
    let map = load(dir.path()).unwrap();
    let keys: Vec<(&str, usize)> = map
        .problems
        .iter()
        .map(|problem| (problem.file.as_str(), problem.line))
        .collect();
    assert_eq!(
        keys,
        vec![
            (".rosetta/areas/a.md", 1),
            (".rosetta/areas/a.md", 1),
            (".rosetta/areas/b.md", 1),
            (".rosetta/areas/b.md", 5),
            (".rosetta/areas/b.md", 5),
            (".rosetta/system.md", 1),
            (".rosetta/system.md", 1),
            (".rosetta/system.md", 1),
        ]
    );
}

#[test]
fn parts_directory_gets_the_version_2_hint() {
    let dir = initialized();
    write(
        dir.path(),
        ".rosetta/parts/old.md",
        node("Old", None).as_bytes(),
    );
    let map = load(dir.path()).unwrap();
    assert!(map.areas.is_empty());
    assert_eq!(
        layout_problems(&map),
        vec![
            problem(
                ".rosetta/parts/",
                0,
                "parts/ is the version 2 layout; rename it to areas/"
            ),
            problem(
                ".rosetta/system.md",
                1,
                "the system has no areas; write an area for each part of the system"
            ),
        ]
    );
}

#[test]
fn load_runs_the_structure_checks() {
    let dir = initialized();
    write_area(dir.path(), "a.md", "A", Some("Lonely"));
    let map = load(dir.path()).unwrap();
    assert!(map.problems.contains(&problem(
        ".rosetta/areas/a.md",
        5,
        "operation \"a/lonely\" is not reachable from any entry point"
    )));
}

#[test]
fn data_files_load_into_map_data_with_parts() {
    let mut files = BTreeMap::new();
    files.insert(
        ".rosetta/system.md".to_string(),
        "# Net\n\nRoutes Firewall traffic.\n".to_string(),
    );
    files.insert(
        ".rosetta/areas/firewall.md".to_string(),
        "# Firewall\n\nRuns Filter.\n\n## Filter\n\nWhen a [packet](data/packet) arrives, check [table](data/table) and [conn](data/conn).\n\n1. Drop bad packets.\n".to_string(),
    );
    files.insert(
        ".rosetta/data/01-net.md".to_string(),
        "# Net data\n\n## Table\n\nAllowed flows.\n\n- [Conn](data/conn)\n\n## Conn\n\nOne flow.\n"
            .to_string(),
    );
    files.insert(
        ".rosetta/data/02-packet.md".to_string(),
        "# Packet data\n\n## Packet\n\nAn IP packet.\n".to_string(),
    );

    let map = load_files(&files);
    assert!(map.problems.is_empty(), "problems: {:?}", map.problems);
    let ids: Vec<&str> = map.data.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, vec!["data/table", "data/conn", "data/packet"]);
    assert_eq!(map.data[0].steps.len(), 1);
    assert_eq!(map.data[0].steps[0].links, vec!["data/conn"]);
}

#[test]
fn duplicate_data_id_is_a_problem() {
    let mut files = BTreeMap::new();
    files.insert(".rosetta/system.md".to_string(), SYSTEM.to_string());
    files.insert(
        ".rosetta/data/a.md".to_string(),
        "# A\n\n## Packet\n\nOne.\n".to_string(),
    );
    files.insert(
        ".rosetta/data/b.md".to_string(),
        "# B\n\n## Packet\n\nTwo.\n".to_string(),
    );
    let map = load_files(&files);
    assert!(map.problems.contains(&problem(
        ".rosetta/data/b.md",
        3,
        "duplicate data \"data/packet\""
    )));
}

#[test]
fn area_named_data_is_a_problem() {
    let mut files = BTreeMap::new();
    files.insert(".rosetta/system.md".to_string(), SYSTEM.to_string());
    files.insert(
        ".rosetta/areas/data.md".to_string(),
        "# Data\n\nHolds things.\n".to_string(),
    );
    files.insert(
        ".rosetta/areas/data/sub.md".to_string(),
        "# Sub\n\nHolds things.\n".to_string(),
    );
    let map = load_files(&files);
    assert!(map.problems.contains(&problem(
        ".rosetta/areas/data.md",
        0,
        "area ID cannot be \"data\"; data belongs under .rosetta/data/"
    )));
    assert!(map.problems.contains(&problem(
        ".rosetta/areas/data/",
        0,
        "area ID cannot be \"data\"; data belongs under .rosetta/data/"
    )));
}

#[test]
fn load_files_empty_returns_empty_map() {
    let map = load_files(&BTreeMap::new());
    assert_eq!(map.system, None);
    assert!(map.areas.is_empty());
    assert!(map.problems.is_empty());
}

#[test]
fn load_files_matches_load_for_same_files() {
    let dir = initialized();
    let sys = "# Shop\n\nSells A and B.\n";
    let area_b = "# B\n\nHolds Zed op.\n\n## Zed op\n\nSummary.\n\nEntry: CLI.\n\n1. Do it.\n";
    let area_a = "# A\n\nHolds X and First.\n\n## First\n\nSummary.\n\n1. Unreachable.\n";
    let area_ax = "# X\n\nHolds Deep one.\n\n## Deep one\n\nSummary.\n\nEntry: HTTP.\n\n1. Run.\n";

    write(dir.path(), ".rosetta/system.md", sys.as_bytes());
    write(dir.path(), ".rosetta/areas/b.md", area_b.as_bytes());
    write(dir.path(), ".rosetta/areas/a.md", area_a.as_bytes());
    write(dir.path(), ".rosetta/areas/a/x.md", area_ax.as_bytes());
    write(dir.path(), ".rosetta/areas/notes.txt", b"ignored");

    let mut files = BTreeMap::new();
    files.insert(".rosetta/system.md".to_string(), sys.to_string());
    files.insert(".rosetta/areas/b.md".to_string(), area_b.to_string());
    files.insert(".rosetta/areas/a.md".to_string(), area_a.to_string());
    files.insert(".rosetta/areas/a/x.md".to_string(), area_ax.to_string());
    files.insert(
        ".rosetta/areas/notes.txt".to_string(),
        "ignored".to_string(),
    );

    assert_eq!(load_files(&files), load(dir.path()).unwrap());
}

#[test]
fn load_marks_template_system_as_waiting_with_problem() {
    let dir = TempDir::new().unwrap();
    rosetta::setup::init(dir.path()).unwrap();
    let map = load(dir.path()).unwrap();
    assert!(map.is_waiting());
    assert_eq!(
        map.problems,
        vec![problem(
            ".rosetta/system.md",
            1,
            "system.md is still the template from rosetta init; describe the system"
        )]
    );

    write(dir.path(), ".rosetta/system.md", SYSTEM.as_bytes());
    let map = load(dir.path()).unwrap();
    assert!(!map.is_waiting());
    assert_eq!(
        map.problems,
        vec![problem(
            ".rosetta/system.md",
            1,
            "the system has no areas; write an area for each part of the system"
        )]
    );
}

#[test]
fn valid_swarm_md_loads_sections_and_adds_delete_problem() {
    let dir = initialized();
    write(dir.path(), ".rosetta/system.md", SYSTEM.as_bytes());
    let swarm =
        "# Swarm\n\n## firewall/rules\n\n- src/rules/\n- src/parse.rs\n\n## net\n\n- src/net/\n";
    write(dir.path(), ".rosetta/swarm.md", swarm.as_bytes());

    let map = load(dir.path()).unwrap();
    assert_eq!(
        map.swarm,
        Some(vec![
            rosetta::map::SwarmSection {
                area: "firewall/rules".to_string(),
                line: 3,
                paths: vec!["src/rules/".to_string(), "src/parse.rs".to_string()],
            },
            rosetta::map::SwarmSection {
                area: "net".to_string(),
                line: 8,
                paths: vec!["src/net/".to_string()],
            },
        ])
    );
    assert_eq!(
        map.problems,
        vec![
            problem(
                ".rosetta/swarm.md",
                1,
                "swarm.md is for planning only; delete it once every area is mapped"
            ),
            problem(
                ".rosetta/system.md",
                1,
                "the system has no areas; write an area for each part of the system"
            ),
        ]
    );

    let mut files = BTreeMap::new();
    files.insert(".rosetta/system.md".to_string(), SYSTEM.to_string());
    files.insert(".rosetta/swarm.md".to_string(), swarm.to_string());
    assert_eq!(load_files(&files), map);
}

#[test]
fn absent_swarm_md_gives_none_and_no_swarm_problem() {
    let mut files = BTreeMap::new();
    files.insert(".rosetta/system.md".to_string(), SYSTEM.to_string());
    let map = load_files(&files);
    assert_eq!(map.swarm, None);
    assert!(!map.problems.iter().any(|p| p.file == ".rosetta/swarm.md"));
}

#[test]
fn malformed_swarm_md_reports_each_problem_with_line() {
    let bad_title = "\n# Other\n- src/a.rs\n";
    let (sections, problems) = rosetta::map::parse_swarm(bad_title);
    assert!(sections.is_empty());
    assert_eq!(
        problems,
        vec![
            problem(".rosetta/swarm.md", 2, "expected \"# Swarm\" first"),
            problem(
                ".rosetta/swarm.md",
                3,
                "expected \"- <path>\" in a swarm section"
            ),
        ]
    );

    let bad_body =
        "# Swarm\nstray line\n## ops\nnot a bullet\n- \n- src/ok.rs\n## ops\n- src/dup.rs\n";
    let (sections, problems) = rosetta::map::parse_swarm(bad_body);
    assert_eq!(
        sections,
        vec![rosetta::map::SwarmSection {
            area: "ops".to_string(),
            line: 3,
            paths: vec!["src/ok.rs".to_string()],
        }]
    );
    assert_eq!(
        problems,
        vec![
            problem(
                ".rosetta/swarm.md",
                2,
                "expected \"- <path>\" in a swarm section"
            ),
            problem(
                ".rosetta/swarm.md",
                4,
                "expected \"- <path>\" in a swarm section"
            ),
            problem(
                ".rosetta/swarm.md",
                5,
                "expected \"- <path>\" in a swarm section"
            ),
            problem(".rosetta/swarm.md", 7, "area \"ops\" has two sections"),
        ]
    );
}
