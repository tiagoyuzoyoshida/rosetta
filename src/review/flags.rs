use std::collections::HashSet;

use crate::anchor::Anchors;
use crate::map::{Graph, Map, PageRef};

use super::compare::{anchors_same_hash, procedure_changed, Comparison};

/// A disagreement between the review's map and the change's own map on one page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flag {
    pub id: String,
    pub text: String,
}

const STALE_TEXT: &str = "The change's map does not match its code here.";
const UNCHANGED_CODE_TEXT: &str = "The change's map rewrites this page, whose code did not change.";
const LEFT_OUT_TEXT: &str = "The change's map leaves out this change.";
const REWRITES_WITHOUT_CHANGE_TEXT: &str =
    "The change's map rewrites this page; the code does not.";

/// Checks `change` against `before`, `after`, `comparison`, and `stale_in_change`.
/// Returns `(flags, also_flags)` in reading order, where `also_flags` names flagged
/// pages that are not in `comparison.changed`.
pub fn check_change_map(
    before: &Map,
    before_anchors: &Anchors,
    after: &Map,
    after_anchors: &Anchors,
    change: &Map,
    comparison: &Comparison,
    stale_in_change: &[String],
) -> (Vec<Flag>, Vec<String>) {
    let before_graph = Graph::new(before);
    let after_graph = Graph::new(after);
    let change_graph = Graph::new(change);

    let changed_ids: HashSet<&str> = comparison.changed.iter().map(|l| l.id.as_str()).collect();
    let stale_set: HashSet<&str> = stale_in_change.iter().map(String::as_str).collect();
    let order = reading_order(&before_graph, &after_graph, &change_graph);

    let mut flags = Vec::new();
    let mut flagged_ids: HashSet<String> = HashSet::new();

    for id in &order {
        if stale_set.contains(id.as_str()) {
            flagged_ids.insert(id.clone());
            flags.push(Flag {
                id: id.clone(),
                text: STALE_TEXT.to_string(),
            });
        }
        if anchors_same_hash(before_anchors, after_anchors, id) {
            if let (Some(b), Some(c)) = (before_graph.procedure(id), change_graph.procedure(id)) {
                if procedure_changed(b, c) {
                    flagged_ids.insert(id.clone());
                    flags.push(Flag {
                        id: id.clone(),
                        text: UNCHANGED_CODE_TEXT.to_string(),
                    });
                }
            }
        }
        if comparison.changes.contains_key(id.as_str()) {
            let left_out = match (
                before_graph.procedure(id),
                after_graph.procedure(id),
                change_graph.procedure(id),
            ) {
                (Some(b), Some(_), Some(c)) => !procedure_changed(b, c),
                (_, Some(_), None) => true,
                (_, None, Some(_)) => true,
                _ => false,
            };
            if left_out {
                flagged_ids.insert(id.clone());
                flags.push(Flag {
                    id: id.clone(),
                    text: LEFT_OUT_TEXT.to_string(),
                });
            }
        } else if !flagged_ids.contains(id.as_str()) {
            let change_rewrote = match (before_graph.procedure(id), change_graph.procedure(id)) {
                (Some(b), Some(c)) => procedure_changed(b, c),
                (None, Some(_)) | (Some(_), None) => true,
                (None, None) => false,
            };
            if change_rewrote {
                flagged_ids.insert(id.clone());
                flags.push(Flag {
                    id: id.clone(),
                    text: REWRITES_WITHOUT_CHANGE_TEXT.to_string(),
                });
            }
        }
    }

    let mut also_flags = Vec::new();
    for id in &order {
        if changed_ids.contains(id.as_str()) || !flagged_ids.contains(id.as_str()) {
            continue;
        }
        if let Some(proc) = after_graph
            .procedure(id)
            .or_else(|| before_graph.procedure(id))
            .or_else(|| change_graph.procedure(id))
        {
            also_flags.push(proc.name.clone());
        }
    }

    (flags, also_flags)
}

/// Parses `<work>/check.md` into meaning flags, or `None` when empty or unrecognized.
pub fn read_check(text: &str) -> Option<Vec<Flag>> {
    let mut flags = Vec::new();
    let mut saw_none = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed == "No differences." {
            saw_none = true;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("- ") {
            if let Some((id, sentence)) = rest.split_once(": ") {
                let id = id.trim();
                let sentence = sentence.trim();
                if !id.is_empty() && !sentence.is_empty() {
                    flags.push(Flag {
                        id: id.to_string(),
                        text: format!("The change's map says: {sentence}"),
                    });
                }
            }
        }
    }
    if !flags.is_empty() {
        Some(flags)
    } else if saw_none {
        Some(Vec::new())
    } else {
        None
    }
}

fn reading_order(
    before_graph: &Graph<'_>,
    after_graph: &Graph<'_>,
    change_graph: &Graph<'_>,
) -> Vec<String> {
    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    for graph in [after_graph, before_graph, change_graph] {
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
