use std::collections::BTreeSet;

use crate::anchor::{Anchors, Report, Status};
use crate::map::{Area, Map, Problem};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AreaFailure {
    Problem(Problem),
    Page { id: String, status: Option<Status> },
    Directory(String),
    File(String),
}

/// Checks one area for completion: problems in its area/data files (except `link target `
/// problems for other workers' pages), unanchored or non-FRESH pages in those files, and
/// any unmapped directories or unanchored files assigned to it in `swarm.md`.
/// Returns `None` when `map` has no area with ID `area`.
pub fn area_failures(
    map: &Map,
    report: &Report,
    problems: &[Problem],
    unmapped: &[String],
    anchors: &Anchors,
    area: &str,
) -> Option<Vec<AreaFailure>> {
    let found = find_area(&map.areas, area)?;
    let area_file = found.file.as_str();
    let data_file = format!(".rosetta/data/{}.md", area.replace('/', "-"));

    let mut failures = Vec::new();
    for problem in problems {
        if (problem.file == area_file || problem.file == data_file)
            && !problem.message.starts_with("link target ")
        {
            failures.push(AreaFailure::Problem(problem.clone()));
        }
    }

    let area_pages = found
        .procedures
        .iter()
        .chain(map.data.iter().filter(|proc| proc.file == data_file));
    for proc in area_pages {
        if let Some(checked_proc) = report.procedures.iter().find(|pc| pc.id == proc.id) {
            if checked_proc.status != Status::Fresh {
                failures.push(AreaFailure::Page {
                    id: proc.id.clone(),
                    status: Some(checked_proc.status),
                });
            }
        } else {
            failures.push(AreaFailure::Page {
                id: proc.id.clone(),
                status: None,
            });
        }
    }

    if let Some(section) = map
        .swarm
        .as_deref()
        .and_then(|sections| sections.iter().find(|section| section.area == area))
    {
        for dir in unmapped {
            let overlaps_section = section.paths.iter().any(|path| {
                (path.ends_with('/') && dir.starts_with(path)) || path.starts_with(dir)
            });
            if overlaps_section {
                failures.push(AreaFailure::Directory(dir.clone()));
            }
        }

        let anchored_paths: BTreeSet<&str> = anchors
            .procedures
            .values()
            .flatten()
            .map(|source| source.path.as_str())
            .collect();
        for path in &section.paths {
            if !path.ends_with('/') && !anchored_paths.contains(path.as_str()) {
                failures.push(AreaFailure::File(path.clone()));
            }
        }
    }

    Some(failures)
}

pub(crate) fn find_area<'a>(areas: &'a [Area], id: &str) -> Option<&'a Area> {
    for area in areas {
        if area.id == id {
            return Some(area);
        }
        if let Some(found) = find_area(&area.areas, id) {
            return Some(found);
        }
    }
    None
}
