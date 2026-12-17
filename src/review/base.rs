use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::anchor::{hash_content, Anchors, Source};
use crate::map;

use super::git::{Git, ReviewError};

pub(super) fn count_mismatches(
    git: &Git,
    commit: &str,
    current_map: &map::Map,
    anchors: &Anchors,
    anchor_problems: usize,
) -> Result<usize, ReviewError> {
    let mut pages = current_map.problems.len() + anchor_problems;
    let mut file_cache: HashMap<String, Option<Vec<u8>>> = HashMap::new();

    for id in current_map.procedure_ids() {
        let Some(sources) = anchors.procedures.get(&id) else {
            pages += 1;
            continue;
        };
        if sources.is_empty() || any_source_differs(git, commit, sources, &mut file_cache)? {
            pages += 1;
        }
    }
    Ok(pages)
}

pub(super) fn stale_pages(
    git: &Git,
    commit: &str,
    current_map: &map::Map,
    anchors: &Anchors,
) -> Result<Vec<String>, ReviewError> {
    let mut stale = Vec::new();
    let mut file_cache: HashMap<String, Option<Vec<u8>>> = HashMap::new();

    for id in current_map.procedure_ids() {
        let Some(sources) = anchors.procedures.get(&id) else {
            continue;
        };
        if !sources.is_empty() && any_source_differs(git, commit, sources, &mut file_cache)? {
            stale.push(id);
        }
    }
    Ok(stale)
}

fn any_source_differs(
    git: &Git,
    commit: &str,
    sources: &[Source],
    file_cache: &mut HashMap<String, Option<Vec<u8>>>,
) -> Result<bool, ReviewError> {
    for source in sources {
        if !file_cache.contains_key(&source.path) {
            let content = git.show(commit, &source.path)?;
            file_cache.insert(source.path.clone(), content);
        }
        let Some(bytes) = file_cache.get(&source.path).and_then(|v| v.as_deref()) else {
            return Ok(true);
        };
        match hash_content(bytes, source.span) {
            Ok(actual) if actual == source.sha256 => {}
            _ => return Ok(true),
        }
    }
    Ok(false)
}

pub(super) fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let target = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}
