use std::collections::{BTreeMap, HashSet};

use crate::anchor::Anchors;
use crate::map::{Graph, Kind, Map, PageRef, Procedure, Step};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Added,
    Removed,
    Changed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub path: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    pub changed: Vec<Listed>,
    pub changes: BTreeMap<String, Change>,
    pub code_only: Vec<String>,
}

pub fn compare(
    before: &Map,
    before_anchors: &Anchors,
    now: &Map,
    now_anchors: &Anchors,
) -> Comparison {
    let before_graph = Graph::new(before);
    let now_graph = Graph::new(now);

    let order_ids = reading_order(&before_graph, &now_graph);
    let mut changed = Vec::new();
    let mut changes = BTreeMap::new();
    let mut code_only = Vec::new();

    for id in order_ids {
        match (before_graph.procedure(&id), now_graph.procedure(&id)) {
            (None, Some(_)) => {
                changes.insert(id, Change::Added);
            }
            (Some(_), None) => {
                changes.insert(id, Change::Removed);
            }
            (Some(before_proc), Some(now_proc)) => {
                if anchors_same_hash(before_anchors, now_anchors, &id) {
                    // Code did not change; treat as code-unchanged even if text differs.
                } else if procedure_changed(before_proc, now_proc) {
                    let mut path = now_graph.canonical_path_names(PageRef::Procedure(&id));
                    path.pop();
                    changed.push(Listed {
                        id: now_proc.id.clone(),
                        name: now_proc.name.clone(),
                        kind: now_proc.kind,
                        path,
                    });
                    changes.insert(id, Change::Changed);
                } else if before_anchors.procedures.get(id.as_str())
                    != now_anchors.procedures.get(id.as_str())
                {
                    code_only.push(now_proc.name.clone());
                }
            }
            (None, None) => {}
        }
    }

    Comparison {
        changed,
        changes,
        code_only,
    }
}

pub(super) fn anchors_same_hash(before: &Anchors, now: &Anchors, id: &str) -> bool {
    let (Some(b), Some(n)) = (before.procedures.get(id), now.procedures.get(id)) else {
        return false;
    };
    !b.is_empty()
        && b.len() == n.len()
        && b.iter()
            .zip(n.iter())
            .all(|(bs, ns)| bs.sha256 == ns.sha256)
}

fn reading_order(before_graph: &Graph<'_>, now_graph: &Graph<'_>) -> Vec<String> {
    let mut ids = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for graph in [now_graph, before_graph] {
        for page in graph.all_pages() {
            if let PageRef::Procedure(id) = page {
                if seen.insert(id.to_string()) {
                    ids.push(id.to_string());
                }
            }
        }
    }
    ids
}

pub(super) fn procedure_changed(before: &Procedure, now: &Procedure) -> bool {
    before.name != now.name
        || before.summary != now.summary
        || !steps_equal(&before.steps, &now.steps)
}

fn steps_equal(a: &[Step], b: &[Step]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter()
        .zip(b.iter())
        .all(|(sa, sb)| sa.text == sb.text && steps_equal(&sa.steps, &sb.steps))
}
