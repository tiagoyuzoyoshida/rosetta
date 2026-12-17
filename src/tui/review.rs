use std::collections::{BTreeMap, HashMap, HashSet};

use crate::anchor::{Anchors, Source, Status};
use crate::map::{Graph, Kind, Map, PageRef, Procedure, Step};
use crate::review::{
    check_change_map, compare, correct, written_corrected, Candidate, Change, ChangeMapState,
    Comparison, Corrected, Flag, Listed,
};

use super::load::Snapshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    Waiting,
    Rewriting,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PageFingerprint {
    name: String,
    summary: String,
    steps: Vec<Step>,
    sources: Vec<Source>,
}

impl PageFingerprint {
    fn from_proc(proc: &Procedure, anchors: &Anchors) -> PageFingerprint {
        PageFingerprint {
            name: proc.name.clone(),
            summary: proc.summary.clone(),
            steps: proc.steps.clone(),
            sources: anchors
                .procedures
                .get(&proc.id)
                .cloned()
                .unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerEntry {
    pub label: String,
    pub query: String,
    pub detail: String,
}

impl PickerEntry {
    pub const STAGED_QUERY: &str = ":staged";

    pub fn staged() -> PickerEntry {
        PickerEntry {
            label: "Staged changes".to_string(),
            query: Self::STAGED_QUERY.to_string(),
            detail: String::new(),
        }
    }

    pub fn from_candidate(candidate: &Candidate) -> PickerEntry {
        PickerEntry {
            label: candidate.name.clone(),
            query: candidate.name.clone(),
            detail: format!("{}  {}", candidate.date, candidate.subject),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picker {
    pub query: String,
    pub entries: Vec<PickerEntry>,
    pub selected: usize,
    pub message: Option<String>,
    pub nothing_staged: bool,
}

impl Picker {
    pub fn new(entries: Vec<PickerEntry>, nothing_staged: bool) -> Picker {
        Picker {
            query: String::new(),
            entries,
            selected: 0,
            message: None,
            nothing_staged,
        }
    }

    pub fn visible(&self) -> Vec<&PickerEntry> {
        if self.query.is_empty() {
            return self.entries.iter().collect();
        }
        let q = self.query.to_lowercase();
        self.entries
            .iter()
            .filter(|entry| entry.label.to_lowercase().contains(&q))
            .collect()
    }

    pub fn move_selection(&mut self, forward: bool) {
        let count = self.visible().len();
        if count == 0 {
            self.selected = 0;
            return;
        }
        self.selected = if forward {
            (self.selected + 1).min(count - 1)
        } else {
            self.selected.saturating_sub(1)
        };
    }

    pub fn push_char(&mut self, c: char) {
        self.query.push(c);
        self.selected = 0;
        self.message = None;
    }

    pub fn pop_char(&mut self) {
        self.query.pop();
        self.selected = 0;
        self.message = None;
    }

    pub fn chosen_query(&self) -> Option<String> {
        let visible = self.visible();
        if let Some(entry) = visible.get(self.selected) {
            return Some(entry.query.clone());
        }
        if self.query.is_empty() {
            None
        } else {
            Some(self.query.clone())
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review {
    branch: String,
    change: String,
    before: Map,
    before_anchors: Anchors,
    change_map_state: ChangeMapState,
    change_map: Option<(Map, Anchors)>,
    stale_in_change: Vec<String>,
    comparison: Option<Comparison>,
    marked_links: HashSet<String>,
    mechanical_flags: Vec<Flag>,
    also_flags: Vec<String>,
    meaning_flags: Option<Vec<Flag>>,
    written: Option<HashMap<String, String>>,
    show_change_version: bool,
    cursor: usize,
    initial_pending: Option<BTreeMap<String, PageFingerprint>>,
    seen_added_or_drifted: HashSet<String>,
    checklist: Vec<(String, String, Kind, Progress)>,
}

impl Review {
    pub fn new(branch: String, change: String, before: Map, before_anchors: Anchors) -> Review {
        Review {
            branch,
            change,
            before,
            before_anchors,
            change_map_state: ChangeMapState::None,
            change_map: None,
            stale_in_change: Vec::new(),
            comparison: None,
            marked_links: HashSet::new(),
            mechanical_flags: Vec::new(),
            also_flags: Vec::new(),
            meaning_flags: None,
            written: None,
            show_change_version: false,
            cursor: 0,
            initial_pending: None,
            seen_added_or_drifted: HashSet::new(),
            checklist: Vec::new(),
        }
    }

    pub fn with_change_map(
        mut self,
        state: ChangeMapState,
        change_map: Option<(Map, Anchors)>,
        stale_in_change: Vec<String>,
    ) -> Self {
        self.change_map_state = state;
        self.change_map = change_map;
        self.stale_in_change = stale_in_change;
        self
    }

    pub fn update(&mut self, snapshot: &Snapshot) {
        self.update_checklist(snapshot);
        if !snapshot.passes() {
            self.comparison = None;
            self.marked_links.clear();
            self.mechanical_flags.clear();
            self.also_flags.clear();
            self.cursor = 0;
            return;
        }
        let comparison = compare(
            &self.before,
            &self.before_anchors,
            &snapshot.map,
            &snapshot.anchors,
        );
        let now_graph = Graph::new(&snapshot.map);
        let mut marked_links: HashSet<String> = comparison
            .changes
            .iter()
            .filter(|(_, change)| **change == Change::Changed)
            .map(|(id, _)| id.clone())
            .collect();
        for id in snapshot.map.procedure_ids() {
            if now_graph
                .reachable_from(&id)
                .iter()
                .any(|target| comparison.changes.contains_key(target))
            {
                marked_links.insert(id);
            }
        }
        let (mechanical_flags, also_flags) = if self.change_map_state == ChangeMapState::Differs {
            if let Some((change_map, _)) = &self.change_map {
                check_change_map(
                    &self.before,
                    &self.before_anchors,
                    &snapshot.map,
                    &snapshot.anchors,
                    change_map,
                    &comparison,
                    &self.stale_in_change,
                )
            } else {
                (Vec::new(), Vec::new())
            }
        } else {
            (Vec::new(), Vec::new())
        };
        self.marked_links = marked_links;
        self.mechanical_flags = mechanical_flags;
        self.also_flags = also_flags;
        self.comparison = Some(comparison);
        let count = self.rows().len();
        self.cursor = if count == 0 {
            0
        } else {
            self.cursor.min(count - 1)
        };
    }

    pub fn rows(&self) -> &[Listed] {
        self.comparison
            .as_ref()
            .map_or(&[], |comparison| comparison.changed.as_slice())
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn selected(&self) -> Option<&Listed> {
        self.rows().get(self.cursor)
    }

    pub fn move_cursor(&mut self, forward: bool) {
        let count = self.rows().len();
        if count == 0 {
            self.cursor = 0;
            return;
        }
        self.cursor = if forward {
            (self.cursor + 1).min(count - 1)
        } else {
            self.cursor.saturating_sub(1)
        };
    }

    pub fn branch(&self) -> &str {
        &self.branch
    }

    pub fn change(&self) -> &str {
        &self.change
    }

    pub fn before(&self) -> &Map {
        &self.before
    }

    pub fn comparison(&self) -> Option<&Comparison> {
        self.comparison.as_ref()
    }

    pub fn change_of(&self, id: &str) -> Option<Change> {
        self.comparison
            .as_ref()
            .and_then(|comparison| comparison.changes.get(id).copied())
    }

    pub fn marks_link(&self, id: &str) -> bool {
        self.marked_links.contains(id)
    }

    pub fn corrected(&self, id: &str, now: &Map) -> Option<Corrected> {
        let comparison = self.comparison.as_ref()?;
        let change = comparison.changes.get(id).copied()?;
        let before_proc = Graph::new(&self.before).procedure(id);
        let now_proc = Graph::new(now).procedure(id);
        if change == Change::Changed {
            if let (Some(sections), Some(b), Some(n)) = (&self.written, before_proc, now_proc) {
                if let Some(body) = sections.get(id) {
                    if let Some(written) = written_corrected(body, b, n) {
                        return Some(written);
                    }
                }
            }
        }
        Some(correct(before_proc, now_proc))
    }

    pub fn set_written(&mut self, written: Option<HashMap<String, String>>) {
        self.written = written;
    }

    pub fn writing(&self) -> bool {
        self.comparison.is_some() && self.written.is_none()
    }

    pub fn change_map_state(&self) -> ChangeMapState {
        self.change_map_state
    }

    pub fn change_map(&self) -> Option<&Map> {
        self.change_map.as_ref().map(|(map, _)| map)
    }

    pub fn set_check(&mut self, flags: Option<Vec<Flag>>) {
        self.meaning_flags = flags;
    }

    pub fn flags_of(&self, id: &str) -> Vec<&Flag> {
        self.mechanical_flags
            .iter()
            .chain(self.meaning_flags.iter().flatten())
            .filter(|flag| flag.id == id)
            .collect()
    }

    pub fn flag_count(&self) -> usize {
        self.mechanical_flags.len() + self.meaning_flags.as_ref().map_or(0, Vec::len)
    }

    pub fn also_flags(&self) -> &[String] {
        &self.also_flags
    }

    pub fn checking(&self) -> bool {
        self.change_map_state == ChangeMapState::Differs
            && self.comparison.is_some()
            && self.meaning_flags.is_none()
    }

    pub fn showing_change_version(&self) -> bool {
        self.show_change_version
    }

    pub fn toggle_change_version(&mut self) {
        if self.change_map_state == ChangeMapState::Differs {
            self.show_change_version = !self.show_change_version;
        }
    }

    pub fn checklist(&self) -> Vec<(String, String, Kind, Progress)> {
        self.checklist.clone()
    }

    fn update_checklist(&mut self, snapshot: &Snapshot) {
        let graph = Graph::new(&snapshot.map);
        let own: BTreeMap<&str, Status> = snapshot
            .report
            .procedures
            .iter()
            .map(|check| (check.id.as_str(), check.status))
            .collect();

        if self.initial_pending.is_none() {
            let mut initial = BTreeMap::new();
            for page in graph.all_pages() {
                if let PageRef::Procedure(id) = page {
                    let status = own.get(id).copied().unwrap_or(Status::Pending);
                    if status != Status::Fresh {
                        if let Some(proc) = graph.procedure(id) {
                            initial.insert(
                                id.to_string(),
                                PageFingerprint::from_proc(proc, &snapshot.anchors),
                            );
                        }
                    }
                }
            }
            self.initial_pending = Some(initial);
        }

        let initial = self.initial_pending.as_ref().expect("initialized above");
        let mut checklist = Vec::new();
        let mut seen = HashSet::new();
        for page in graph.all_pages() {
            let PageRef::Procedure(id) = page else {
                continue;
            };
            if !seen.insert(id) {
                continue;
            }
            let Some(proc) = graph.procedure(id) else {
                continue;
            };
            let status = own.get(id).copied().unwrap_or(Status::Pending);
            let fresh = status == Status::Fresh;
            if let Some(initial_fp) = initial.get(id) {
                let progress = if fresh {
                    Progress::Done
                } else if PageFingerprint::from_proc(proc, &snapshot.anchors) != *initial_fp {
                    Progress::Rewriting
                } else {
                    Progress::Waiting
                };
                checklist.push((proc.id.clone(), proc.name.clone(), proc.kind, progress));
            } else if !fresh || self.seen_added_or_drifted.contains(id) {
                self.seen_added_or_drifted.insert(id.to_string());
                let progress = if fresh {
                    Progress::Done
                } else {
                    Progress::Rewriting
                };
                checklist.push((proc.id.clone(), proc.name.clone(), proc.kind, progress));
            }
        }
        self.checklist = checklist;
    }
}
