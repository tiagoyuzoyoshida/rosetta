use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::load::SYSTEM_PATH;
use super::model::{plain_text, Area, Kind, Map, Problem, Procedure, Step};

/// A page in the map: the system, an area, or a procedure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PageRef<'a> {
    System,
    Area(&'a str),
    Procedure(&'a str),
}

impl<'a> From<Child<'a>> for PageRef<'a> {
    fn from(child: Child<'a>) -> Self {
        match child {
            Child::Area(area) => PageRef::Area(&area.id),
            Child::Procedure(procedure) => PageRef::Procedure(&procedure.id),
        }
    }
}

/// A search match from `Graph::find`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit<'a> {
    pub page: PageRef<'a>,
    pub id: &'a str,
    pub name: &'a str,
    pub kind: Option<Kind>,
    pub path: Vec<PageRef<'a>>,
}

/// A child of the system or of an area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Child<'a> {
    Area(&'a Area),
    Procedure(&'a Procedure),
}

impl Child<'_> {
    pub fn name(&self) -> &str {
        match self {
            Child::Area(area) => &area.name,
            Child::Procedure(procedure) => &procedure.name,
        }
    }
}

/// The procedures of a map and the links between them.
pub struct Graph<'a> {
    map: &'a Map,
    /// Procedure IDs in map order: each area's procedures, then its sub-areas, then data.
    order: Vec<&'a str>,
    procedures: BTreeMap<&'a str, &'a Procedure>,
    areas: BTreeMap<&'a str, &'a Area>,
}

impl<'a> Graph<'a> {
    pub fn new(map: &'a Map) -> Graph<'a> {
        let mut graph = Graph {
            map,
            order: Vec::new(),
            procedures: BTreeMap::new(),
            areas: BTreeMap::new(),
        };
        graph.add_areas(&map.areas);
        for data in &map.data {
            graph.order.push(&data.id);
            graph.procedures.entry(&data.id).or_insert(data);
        }
        graph
    }

    fn add_areas(&mut self, areas: &'a [Area]) {
        for area in areas {
            self.areas.insert(&area.id, area);
            for procedure in &area.procedures {
                self.order.push(&procedure.id);
                self.procedures.insert(&procedure.id, procedure);
            }
            self.add_areas(&area.areas);
        }
    }

    pub fn procedure(&self, id: &str) -> Option<&'a Procedure> {
        self.procedures.get(id).copied()
    }

    pub fn area(&self, id: &str) -> Option<&'a Area> {
        self.areas.get(id).copied()
    }

    pub fn page_name(&self, page: PageRef<'a>) -> Option<&'a str> {
        match page {
            PageRef::System => Some(
                self.map
                    .system
                    .as_ref()
                    .map_or("System", |s| s.name.as_str()),
            ),
            PageRef::Area(id) => self.area(id).map(|a| a.name.as_str()),
            PageRef::Procedure(id) => self.procedure(id).map(|p| p.name.as_str()),
        }
    }

    /// The shortest path from the system to `goal`, ties broken by screen order. A procedure
    /// no link leads to falls back to the path of its area.
    pub fn canonical_path(&self, goal: PageRef<'a>) -> Vec<PageRef<'a>> {
        let mut parents: BTreeMap<PageRef<'a>, PageRef<'a>> = BTreeMap::new();
        let mut seen = BTreeSet::from([PageRef::System]);
        let mut queue = VecDeque::from([PageRef::System]);
        while let Some(current) = queue.pop_front() {
            if current == goal {
                break;
            }
            for next in self.outgoing(current) {
                if seen.insert(next) {
                    parents.insert(next, current);
                    queue.push_back(next);
                }
            }
        }
        if !seen.contains(&goal) {
            return self.fallback_path(goal);
        }
        let mut hops = Vec::new();
        let mut at = goal;
        while let Some(parent) = parents.remove(&at) {
            hops.push(std::mem::replace(&mut at, parent));
        }
        hops.push(PageRef::System);
        hops.reverse();
        hops
    }

    /// Names along the canonical path to `goal`, excluding the system root.
    pub fn canonical_path_names(&self, goal: PageRef<'a>) -> Vec<String> {
        self.canonical_path(goal)
            .into_iter()
            .skip(1)
            .filter_map(|page| self.page_name(page).map(str::to_string))
            .collect()
    }

    fn outgoing(&self, page: PageRef<'a>) -> Vec<PageRef<'a>> {
        match page {
            PageRef::System => self.children(None).into_iter().map(PageRef::from).collect(),
            PageRef::Area(id) => self
                .children(Some(id))
                .into_iter()
                .map(PageRef::from)
                .collect(),
            PageRef::Procedure(id) => self
                .links_from(id)
                .into_iter()
                .filter_map(|target| self.procedure(&target).map(|p| PageRef::Procedure(&p.id)))
                .collect(),
        }
    }

    fn fallback_path(&self, goal: PageRef<'a>) -> Vec<PageRef<'a>> {
        let owner = match goal {
            PageRef::Procedure(id) => id
                .rsplit_once('/')
                .map(|(area, _)| area)
                .filter(|area| self.areas.contains_key(area)),
            PageRef::System | PageRef::Area(_) => None,
        };
        let mut hops = match owner {
            Some(area) => self.canonical_path(PageRef::Area(area)),
            None => vec![PageRef::System],
        };
        if goal != PageRef::System {
            hops.push(goal);
        }
        hops
    }

    /// Every area and procedure in map order: each area followed by its procedures
    /// and its sub-areas, then data.
    pub fn all_pages(&self) -> Vec<PageRef<'a>> {
        let mut pages = Vec::new();
        collect_area_pages(&self.map.areas, &mut pages);
        for data in &self.map.data {
            pages.push(PageRef::Procedure(&data.id));
        }
        pages
    }

    /// Pages whose name contains `query` (case-insensitive), then those whose summary does,
    /// in map order within each group.
    pub fn find(&self, query: &str) -> Vec<SearchHit<'a>> {
        let q = query.to_lowercase();
        let mut by_name = Vec::new();
        let mut by_summary = Vec::new();
        for page in self.all_pages() {
            let (id, name, kind, paragraphs) = match page {
                PageRef::System => continue,
                PageRef::Area(id) => {
                    let Some(area) = self.area(id) else {
                        continue;
                    };
                    (
                        area.id.as_str(),
                        area.name.as_str(),
                        None,
                        area.paragraphs.as_slice(),
                    )
                }
                PageRef::Procedure(id) => {
                    let Some(proc) = self.procedure(id) else {
                        continue;
                    };
                    (
                        proc.id.as_str(),
                        proc.name.as_str(),
                        Some(proc.kind),
                        std::slice::from_ref(&proc.summary),
                    )
                }
            };
            let name_match = q.is_empty() || name.to_lowercase().contains(&q);
            let summary_match = !name_match
                && paragraphs
                    .iter()
                    .any(|p| plain_text(p).to_lowercase().contains(&q));
            if !name_match && !summary_match {
                continue;
            }
            let hit = SearchHit {
                page,
                id,
                name,
                kind,
                path: self.canonical_path(page),
            };
            if name_match {
                by_name.push(hit);
            } else {
                by_summary.push(hit);
            }
        }
        by_name.extend(by_summary);
        by_name
    }

    /// The IDs of the entry points, in map order.
    pub fn entry_points(&self) -> Vec<&'a str> {
        self.order
            .iter()
            .copied()
            .filter(|id| self.procedures[id].kind == Kind::Entry)
            .collect()
    }

    /// Every link target in the procedure's summary and steps, in order.
    /// Targets are not checked to exist.
    pub fn links_from(&self, id: &str) -> Vec<String> {
        let Some(procedure) = self.procedure(id) else {
            return Vec::new();
        };
        let mut links = procedure.summary_links();
        for (_, target) in self.step_links(id) {
            links.push(target.to_string());
        }
        links
    }

    fn all_links(&self, id: &str) -> Vec<(usize, String)> {
        let Some(procedure) = self.procedure(id) else {
            return Vec::new();
        };
        let mut links: Vec<(usize, String)> = procedure
            .summary_links()
            .into_iter()
            .map(|target| (procedure.line, target))
            .collect();
        for (line, target) in self.step_links(id) {
            links.push((line, target.to_string()));
        }
        links
    }

    fn step_links(&self, id: &str) -> Vec<(usize, &'a str)> {
        let mut links = Vec::new();
        if let Some(procedure) = self.procedure(id) {
            collect_links(&procedure.steps, &mut links);
        }
        links
    }

    /// The procedure itself and every procedure its links lead to, directly or not. Links
    /// to unknown procedures are skipped. Empty when `id` is not a procedure.
    pub fn reachable_from(&self, id: &str) -> BTreeSet<String> {
        let mut reached = BTreeSet::new();
        let mut pending: Vec<String> = self
            .procedure(id)
            .map(|found| found.id.clone())
            .into_iter()
            .collect();
        while let Some(current) = pending.pop() {
            if !reached.insert(current.clone()) {
                continue;
            }
            for target in self.links_from(&current) {
                if self.procedures.contains_key(target.as_str()) {
                    pending.push(target);
                }
            }
        }
        reached
    }

    /// Entry points and operations whose summary or steps link to `id`, in ID order.
    pub fn appears_in(&self, id: &str) -> Vec<&'a Procedure> {
        self.procedures
            .values()
            .copied()
            .filter(|procedure| {
                matches!(procedure.kind, Kind::Entry | Kind::Operation)
                    && self.links_from(&procedure.id).iter().any(|t| t == id)
            })
            .collect()
    }

    /// Data pages whose parts link to `id`, in ID order.
    pub fn part_of(&self, id: &str) -> Vec<&'a Procedure> {
        self.procedures
            .values()
            .copied()
            .filter(|procedure| {
                procedure.kind == Kind::Data
                    && self
                        .step_links(&procedure.id)
                        .into_iter()
                        .any(|(_, target)| target == id)
            })
            .collect()
    }

    /// The children of an area, or of the system when `area_id` is `None`: sub-areas
    /// first, then entry points. Empty for an unknown area.
    pub fn children(&self, area_id: Option<&str>) -> Vec<Child<'a>> {
        let Some(area_id) = area_id else {
            return self.map.areas.iter().map(Child::Area).collect();
        };
        let Some(area) = self.areas.get(area_id) else {
            return Vec::new();
        };
        let sub_areas = area.areas.iter().map(Child::Area);
        let entries = area
            .procedures
            .iter()
            .filter(|procedure| procedure.kind == Kind::Entry)
            .map(Child::Procedure);
        sub_areas.chain(entries).collect()
    }
}

fn collect_area_pages<'a>(areas: &'a [Area], pages: &mut Vec<PageRef<'a>>) {
    for area in areas {
        pages.push(PageRef::Area(&area.id));
        for procedure in &area.procedures {
            pages.push(PageRef::Procedure(&procedure.id));
        }
        collect_area_pages(&area.areas, pages);
    }
}

fn collect_links<'a>(steps: &'a [Step], links: &mut Vec<(usize, &'a str)>) {
    for step in steps {
        for target in &step.links {
            links.push((step.line, target));
        }
        collect_links(&step.steps, links);
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct NormStep {
    text: String,
    steps: Vec<NormStep>,
}

fn normalize_step(step: &Step) -> NormStep {
    NormStep {
        text: step.text.split_whitespace().collect::<Vec<_>>().join(" "),
        steps: step.steps.iter().map(normalize_step).collect(),
    }
}

fn collect_repeated_blocks(
    steps: &[Step],
    file: &str,
    seen: &mut BTreeMap<Vec<NormStep>, usize>,
    problems: &mut Vec<Problem>,
) {
    for step in steps {
        if !step.steps.is_empty() {
            let block: Vec<NormStep> = step.steps.iter().map(normalize_step).collect();
            if let Some(&first_line) = seen.get(&block) {
                problems.push(Problem {
                    file: file.to_string(),
                    line: step.line,
                    message: format!(
                        "this block repeats the block at line {first_line}; say its condition once"
                    ),
                });
            } else {
                seen.insert(block, step.line);
            }
            collect_repeated_blocks(&step.steps, file, seen, problems);
        }
    }
}

fn collect_empty_areas(areas: &[Area], problems: &mut Vec<Problem>) {
    for area in areas {
        let has_entry = area
            .procedures
            .iter()
            .any(|procedure| procedure.kind == Kind::Entry);
        if area.areas.is_empty() && !has_entry {
            problems.push(Problem {
                file: area.file.clone(),
                line: 1,
                message: format!("area \"{}\" has no sub-areas or entry points", area.id),
            });
        }
        collect_empty_areas(&area.areas, problems);
    }
}

/// The structure checks of I12: link targets, reachability, bodies, and parents that name
/// their children. Problems carry the file and line named in `FORMAT.md`.
pub fn check(map: &Map) -> Vec<Problem> {
    let graph = Graph::new(map);
    let mut problems = graph.check_links();
    problems.extend(graph.check_reachability());
    problems.extend(graph.check_procedure_bodies());
    problems.extend(graph.check_repeated_blocks());
    problems.extend(graph.check_empty_areas());
    problems.extend(graph.check_children_named());
    problems
}

impl Graph<'_> {
    fn check_links(&self) -> Vec<Problem> {
        let mut problems = Vec::new();
        for id in &self.order {
            let Some(procedure) = self.procedure(id) else {
                continue;
            };
            for (line, target) in self.all_links(id) {
                match self.procedure(&target) {
                    None => problems.push(Problem {
                        file: procedure.file.clone(),
                        line,
                        message: format!("link target \"{target}\" is not an operation or data"),
                    }),
                    Some(found) if found.kind == Kind::Entry => problems.push(Problem {
                        file: procedure.file.clone(),
                        line,
                        message: format!(
                            "link target \"{target}\" is an entry point, not an operation or data"
                        ),
                    }),
                    Some(_) => {}
                }
            }
        }
        problems
    }

    fn check_reachability(&self) -> Vec<Problem> {
        let reachable: BTreeSet<String> = self
            .entry_points()
            .into_iter()
            .flat_map(|id| self.reachable_from(id))
            .collect();
        let data_linked_from_code: BTreeSet<String> = reachable
            .iter()
            .filter(|id| {
                self.procedure(id)
                    .is_some_and(|p| matches!(p.kind, Kind::Entry | Kind::Operation))
            })
            .flat_map(|id| self.links_from(id))
            .collect();

        let mut problems = Vec::new();
        for id in &self.order {
            let Some(procedure) = self.procedure(id) else {
                continue;
            };
            match procedure.kind {
                Kind::Entry => {}
                Kind::Operation if !reachable.contains(*id) => {
                    problems.push(Problem {
                        file: procedure.file.clone(),
                        line: procedure.line,
                        message: format!(
                            "operation \"{id}\" is not reachable from any entry point"
                        ),
                    });
                }
                Kind::Data if !data_linked_from_code.contains(*id) => {
                    problems.push(Problem {
                        file: procedure.file.clone(),
                        line: procedure.line,
                        message: format!(
                            "data \"{id}\" is not linked from any reachable entry point or operation"
                        ),
                    });
                }
                Kind::Operation | Kind::Data => {}
            }
        }
        problems
    }

    fn check_procedure_bodies(&self) -> Vec<Problem> {
        let mut problems = Vec::new();
        for id in &self.order {
            let Some(procedure) = self.procedure(id) else {
                continue;
            };
            match procedure.kind {
                Kind::Entry if procedure.steps.is_empty() => {
                    problems.push(Problem {
                        file: procedure.file.clone(),
                        line: procedure.line,
                        message: format!("entry point \"{id}\" has no steps"),
                    });
                }
                Kind::Operation if !procedure.steps.is_empty() => {
                    let links_operation = self.step_links(id).into_iter().any(|(_, target)| {
                        self.procedure(target)
                            .is_some_and(|found| found.kind == Kind::Operation)
                    });
                    if !links_operation {
                        problems.push(Problem {
                            file: procedure.file.clone(),
                            line: procedure.line,
                            message: format!("operation \"{id}\" has steps that link no operation"),
                        });
                    }
                }
                _ => {}
            }
        }
        problems
    }

    fn check_repeated_blocks(&self) -> Vec<Problem> {
        let mut problems = Vec::new();
        for id in &self.order {
            let Some(procedure) = self.procedure(id) else {
                continue;
            };
            if !matches!(procedure.kind, Kind::Entry | Kind::Operation) {
                continue;
            }
            let mut seen = BTreeMap::new();
            collect_repeated_blocks(&procedure.steps, &procedure.file, &mut seen, &mut problems);
        }
        problems
    }

    fn check_empty_areas(&self) -> Vec<Problem> {
        let mut problems = Vec::new();
        if self.map.system.is_some() && self.map.areas.is_empty() && !self.map.is_waiting() {
            problems.push(Problem {
                file: SYSTEM_PATH.to_string(),
                line: 1,
                message: "the system has no areas; write an area for each part of the system"
                    .to_string(),
            });
        }
        collect_empty_areas(&self.map.areas, &mut problems);
        problems
    }

    fn check_children_named(&self) -> Vec<Problem> {
        let mut problems = Vec::new();
        if let Some(system) = &self.map.system {
            let prose = system.paragraphs.join(" ");
            problems.extend(self.unnamed_children(SYSTEM_PATH, &prose, None));
        }
        for area in self.areas.values() {
            let prose = area.paragraphs.join(" ");
            problems.extend(self.unnamed_children(&area.file, &prose, Some(&area.id)));
        }
        problems
    }

    fn unnamed_children(&self, file: &str, prose: &str, area_id: Option<&str>) -> Vec<Problem> {
        let prose = prose.to_lowercase();
        self.children(area_id)
            .iter()
            .filter(|child| !prose.contains(&child.name().to_lowercase()))
            .map(|child| Problem {
                file: file.to_string(),
                line: 1,
                message: format!("prose does not name child \"{}\"", child.name()),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::System;

    fn proc(id: &str, name: &str, kind: Kind, summary: &str, links: Vec<&str>) -> Procedure {
        let steps = links
            .into_iter()
            .enumerate()
            .map(|(i, target)| Step {
                text: format!("Use [it]({target})."),
                line: i + 10,
                links: vec![target.to_string()],
                steps: Vec::new(),
            })
            .collect();
        Procedure {
            id: id.to_string(),
            name: name.to_string(),
            file: ".rosetta/areas/ops.md".to_string(),
            line: 5,
            summary: summary.to_string(),
            steps,
            kind,
        }
    }

    fn sample_map() -> Map {
        Map {
            system: Some(System {
                name: "Demo".to_string(),
                paragraphs: vec!["See Ops.".to_string()],
            }),
            areas: vec![Area {
                id: "ops".to_string(),
                name: "Ops".to_string(),
                file: ".rosetta/areas/ops.md".to_string(),
                paragraphs: vec!["Holds Start and Deep.".to_string()],
                procedures: vec![
                    proc(
                        "ops/start",
                        "Start",
                        Kind::Entry,
                        "When started, runs.",
                        vec!["ops/mid", "ops/shared"],
                    ),
                    proc(
                        "ops/mid",
                        "Mid",
                        Kind::Operation,
                        "Calls shared.",
                        vec!["ops/shared"],
                    ),
                    proc(
                        "ops/shared",
                        "Shared",
                        Kind::Operation,
                        "Uses [packet](data/packet) and [token](data/token).",
                        vec![],
                    ),
                    proc(
                        "ops/orphan",
                        "Orphan",
                        Kind::Operation,
                        "Unreachable operation.",
                        vec![],
                    ),
                ],
                areas: Vec::new(),
            }],
            data: vec![
                proc(
                    "data/packet",
                    "Packet",
                    Kind::Data,
                    "A network packet with a shared header.",
                    vec![],
                ),
                proc("data/token", "Token", Kind::Data, "An auth token.", vec![]),
            ],
            swarm: None,
            problems: Vec::new(),
        }
    }

    #[test]
    fn canonical_path_picks_shortest_and_falls_back_to_area() {
        let map = sample_map();
        let graph = Graph::new(&map);

        assert_eq!(
            graph.canonical_path_names(PageRef::Procedure("ops/shared")),
            vec!["Ops", "Start", "Shared"]
        );
        assert_eq!(
            graph.canonical_path_names(PageRef::Procedure("ops/orphan")),
            vec!["Ops", "Orphan"]
        );
        assert_eq!(
            graph.canonical_path_names(PageRef::Procedure("data/packet")),
            vec!["Ops", "Start", "Shared", "Packet"]
        );
    }

    #[test]
    fn find_ranks_name_matches_before_summary_case_insensitively() {
        let map = sample_map();
        let graph = Graph::new(&map);

        let hits: Vec<&str> = graph.find("SHARED").into_iter().map(|h| h.id).collect();
        assert_eq!(hits, vec!["ops/shared", "ops/mid", "data/packet"]);
    }

    #[test]
    fn find_matches_summary_text_not_link_targets() {
        let map = sample_map();
        let graph = Graph::new(&map);

        let hits: Vec<&str> = graph.find("data/token").into_iter().map(|h| h.id).collect();
        assert!(hits.is_empty());
    }
}
