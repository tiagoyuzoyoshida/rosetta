use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

use super::graph;
use super::model::{Area, Map, Problem, Procedure, System};
use super::read::{read_area, read_data, read_system};
use super::swarm::{parse_swarm, SwarmSection, SWARM_PATH};

const ROSETTA_DIR: &str = ".rosetta";
pub(super) const SYSTEM_PATH: &str = ".rosetta/system.md";
const AREAS_DIR: &str = ".rosetta/areas";
const DATA_DIR: &str = ".rosetta/data";
const OLD_PARTS_DIR: &str = ".rosetta/parts";
const AREA_EXTENSION: &str = ".md";
const MISSING_SYSTEM: &str = "missing system.md";
const WAITING_SYSTEM: &str =
    "system.md is still the template from rosetta init; describe the system";
const PARTS_HINT: &str = "parts/ is the version 2 layout; rename it to areas/";
const BAD_NAME: &str = "name must be lowercase letters, digits, and \"-\"";
const DATA_AREA_FORBIDDEN: &str = "area ID cannot be \"data\"; data belongs under .rosetta/data/";
pub const SWARM_DELETE_HINT: &str =
    "swarm.md is for planning only; delete it once every area is mapped";

/// Why a map could not be loaded.
#[derive(Debug)]
pub enum LoadError {
    /// `<root>/.rosetta` is not a directory.
    NotInitialized,
    /// `path` is repository-relative.
    Io { path: String, message: String },
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::NotInitialized => write!(
                f,
                "no .rosetta/ directory here; run `rosetta init` or ask an agent to map the repository"
            ),
            LoadError::Io { path, message } => write!(f, "cannot read {path}: {message}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// Reads `<repo_root>/.rosetta/` into a `Map`. Fails only when `.rosetta/` is not a
/// directory, or when a directory under it cannot be listed. Unreadable or non-UTF-8
/// files, and every format problem, become `Map::problems`, sorted by file, then line.
pub fn load(repo_root: &Path) -> Result<Map, LoadError> {
    load_tree(&Disk(repo_root))
}

/// Reads an in-memory `.rosetta/` tree keyed by repository-relative path into a `Map`.
pub fn load_files(files: &BTreeMap<String, String>) -> Map {
    load_tree(&Memory(files)).unwrap_or(Map {
        system: None,
        areas: Vec::new(),
        data: Vec::new(),
        swarm: None,
        problems: Vec::new(),
    })
}

trait Tree {
    fn is_dir(&self, path: &str) -> bool;
    fn exists(&self, path: &str) -> bool;
    fn list(&self, dir: &str) -> Result<DirNames, LoadError>;
    fn read(&self, path: &str) -> Result<String, String>;
}

struct Disk<'a>(&'a Path);

impl Tree for Disk<'_> {
    fn is_dir(&self, path: &str) -> bool {
        self.0.join(path).is_dir()
    }

    fn exists(&self, path: &str) -> bool {
        self.0.join(path).exists()
    }

    fn list(&self, dir: &str) -> Result<DirNames, LoadError> {
        let io_error = |error: io::Error| LoadError::Io {
            path: dir.to_string(),
            message: error.to_string(),
        };
        let mut names = DirNames {
            files: Vec::new(),
            dirs: Vec::new(),
        };
        for entry in fs::read_dir(self.0.join(dir)).map_err(io_error)? {
            let entry = entry.map_err(io_error)?;
            let file_type = entry.file_type().map_err(io_error)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if file_type.is_file() {
                names.files.push(name);
            } else if file_type.is_dir() {
                names.dirs.push(name);
            }
        }
        names.files.sort();
        names.dirs.sort();
        Ok(names)
    }

    fn read(&self, path: &str) -> Result<String, String> {
        fs::read_to_string(self.0.join(path)).map_err(|error| error.to_string())
    }
}

struct Memory<'a>(&'a BTreeMap<String, String>);

impl Tree for Memory<'_> {
    fn is_dir(&self, path: &str) -> bool {
        let prefix = format!("{path}/");
        self.0.keys().any(|key| key.starts_with(&prefix))
    }

    fn exists(&self, path: &str) -> bool {
        self.0.contains_key(path) || self.is_dir(path)
    }

    fn list(&self, dir: &str) -> Result<DirNames, LoadError> {
        let prefix = format!("{dir}/");
        let mut files = BTreeSet::new();
        let mut dirs = BTreeSet::new();
        for key in self.0.keys() {
            let Some(rest) = key.strip_prefix(&prefix) else {
                continue;
            };
            if let Some((first, _)) = rest.split_once('/') {
                if !first.is_empty() {
                    dirs.insert(first.to_string());
                }
            } else if !rest.is_empty() {
                files.insert(rest.to_string());
            }
        }
        Ok(DirNames {
            files: files.into_iter().collect(),
            dirs: dirs.into_iter().collect(),
        })
    }

    fn read(&self, path: &str) -> Result<String, String> {
        self.0
            .get(path)
            .cloned()
            .ok_or_else(|| "file not found".to_string())
    }
}

fn load_tree(tree: &dyn Tree) -> Result<Map, LoadError> {
    if !tree.is_dir(ROSETTA_DIR) {
        return Err(LoadError::NotInitialized);
    }
    let mut problems = Vec::new();
    let system = load_system(tree, &mut problems);
    let areas = if tree.exists(AREAS_DIR) {
        load_areas(tree, AREAS_DIR, "", &mut problems)?
    } else {
        Vec::new()
    };
    let data = if tree.exists(DATA_DIR) {
        load_data(tree, &mut problems)?
    } else {
        Vec::new()
    };
    let swarm = load_swarm(tree, &mut problems);
    if tree.exists(OLD_PARTS_DIR) {
        problems.push(file_problem(&format!("{OLD_PARTS_DIR}/"), PARTS_HINT));
    }
    let mut map = Map {
        system,
        areas,
        data,
        swarm,
        problems,
    };
    if map.is_waiting() {
        map.problems.push(Problem {
            file: SYSTEM_PATH.to_string(),
            line: 1,
            message: WAITING_SYSTEM.to_string(),
        });
    }
    map.problems.extend(graph::check(&map));
    map.problems
        .sort_by(|a, b| a.file.cmp(&b.file).then(a.line.cmp(&b.line)));
    Ok(map)
}

fn file_problem(file: &str, message: &str) -> Problem {
    Problem {
        file: file.to_string(),
        line: 0,
        message: message.to_string(),
    }
}

fn load_swarm(tree: &dyn Tree, problems: &mut Vec<Problem>) -> Option<Vec<SwarmSection>> {
    if !tree.exists(SWARM_PATH) {
        return None;
    }
    problems.push(Problem {
        file: SWARM_PATH.to_string(),
        line: 1,
        message: SWARM_DELETE_HINT.to_string(),
    });
    let source = match tree.read(SWARM_PATH) {
        Ok(source) => source,
        Err(message) => {
            problems.push(file_problem(SWARM_PATH, &cannot_read(&message)));
            return Some(Vec::new());
        }
    };
    let (sections, swarm_problems) = parse_swarm(&source);
    problems.extend(swarm_problems);
    Some(sections)
}

fn load_system(tree: &dyn Tree, problems: &mut Vec<Problem>) -> Option<System> {
    if !tree.exists(SYSTEM_PATH) {
        problems.push(file_problem(SYSTEM_PATH, MISSING_SYSTEM));
        return None;
    }
    let source = match tree.read(SYSTEM_PATH) {
        Ok(source) => source,
        Err(message) => {
            problems.push(file_problem(SYSTEM_PATH, &cannot_read(&message)));
            return None;
        }
    };
    let (system, read_problems) = read_system(SYSTEM_PATH, &source);
    problems.extend(read_problems);
    system
}

fn cannot_read(message: &str) -> String {
    format!("cannot read: {message}")
}

fn is_slug(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

struct DirNames {
    files: Vec<String>,
    dirs: Vec<String>,
}

/// Loads the areas of one directory under `areas/`. `id_prefix` is empty or ends in `/`.
fn load_areas(
    tree: &dyn Tree,
    dir: &str,
    id_prefix: &str,
    problems: &mut Vec<Problem>,
) -> Result<Vec<Area>, LoadError> {
    let names = tree.list(dir)?;
    let mut areas = Vec::new();
    for file_name in &names.files {
        let Some(stem) = file_name.strip_suffix(AREA_EXTENSION) else {
            continue;
        };
        let path = format!("{dir}/{file_name}");
        if id_prefix.is_empty() && stem == "data" {
            problems.push(file_problem(&path, DATA_AREA_FORBIDDEN));
            continue;
        }
        if !is_slug(stem) {
            problems.push(file_problem(&path, BAD_NAME));
            continue;
        }
        let id = format!("{id_prefix}{stem}");
        let Some(mut area) = load_area(tree, &path, &id, problems) else {
            continue;
        };
        if names.dirs.iter().any(|name| name == stem) {
            let sub_dir = format!("{dir}/{stem}");
            area.areas = load_areas(tree, &sub_dir, &format!("{id}/"), problems)?;
        }
        areas.push(area);
    }
    for dir_name in &names.dirs {
        let path = format!("{dir}/{dir_name}");
        if id_prefix.is_empty() && dir_name == "data" {
            problems.push(file_problem(&format!("{path}/"), DATA_AREA_FORBIDDEN));
            continue;
        }
        if !is_slug(dir_name) {
            problems.push(file_problem(&path, BAD_NAME));
        } else if !names
            .files
            .iter()
            .any(|name| name.strip_suffix(AREA_EXTENSION) == Some(dir_name))
        {
            problems.push(file_problem(
                &format!("{path}/"),
                &format!("sub-areas need a parent file {dir_name}{AREA_EXTENSION}"),
            ));
        }
    }
    Ok(areas)
}

fn load_area(tree: &dyn Tree, path: &str, id: &str, problems: &mut Vec<Problem>) -> Option<Area> {
    let source = match tree.read(path) {
        Ok(source) => source,
        Err(message) => {
            problems.push(file_problem(path, &cannot_read(&message)));
            return None;
        }
    };
    let (area, read_problems) = read_area(path, id, &source);
    problems.extend(read_problems);
    area
}

fn load_data(tree: &dyn Tree, problems: &mut Vec<Problem>) -> Result<Vec<Procedure>, LoadError> {
    let names = tree.list(DATA_DIR)?;
    let mut data = Vec::new();
    let mut seen_ids = BTreeSet::new();
    for file_name in &names.files {
        if !file_name.ends_with(AREA_EXTENSION) {
            continue;
        }
        let path = format!("{DATA_DIR}/{file_name}");
        let source = match tree.read(&path) {
            Ok(source) => source,
            Err(message) => {
                problems.push(file_problem(&path, &cannot_read(&message)));
                continue;
            }
        };
        let (file_data, read_problems) = read_data(&path, &source);
        problems.extend(read_problems);
        for proc in file_data {
            if proc.id != "data/" && !seen_ids.insert(proc.id.clone()) {
                problems.push(Problem {
                    file: proc.file.clone(),
                    line: proc.line,
                    message: format!("duplicate data \"{}\"", proc.id),
                });
            }
            data.push(proc);
        }
    }
    Ok(data)
}
