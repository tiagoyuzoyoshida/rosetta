use std::collections::BTreeSet;

use crate::map::Kind;

use super::view::{ItemKind, NavKind, Target, View};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinderMode {
    Insert,
    Normal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinderResult {
    pub target: Target,
    pub name: String,
    pub kind: Option<Kind>,
    /// Name of the area or page this result is reached from (plain search only).
    pub from: String,
    pub depth: usize,
    pub expandable: bool,
    pub expanded: bool,
    pub tree_path: Vec<Target>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finder {
    pub origin: Target,
    pub query: String,
    pub mode: FinderMode,
    pub results: Vec<FinderResult>,
    pub selection: usize,
    pub expanded: BTreeSet<Vec<Target>>,
}

impl Finder {
    pub fn new(origin: Target, view: &View) -> Finder {
        let mut finder = Finder {
            origin,
            query: String::new(),
            mode: FinderMode::Insert,
            results: Vec::new(),
            selection: 0,
            expanded: BTreeSet::new(),
        };
        finder.recompute(view);
        finder
    }

    pub fn is_tree(&self) -> bool {
        self.query.is_empty() || self.query.starts_with('.')
    }

    fn tree_root(&self) -> Target {
        if self.query.is_empty() {
            Target::System
        } else {
            self.origin.clone()
        }
    }

    pub fn is_insert(&self) -> bool {
        self.mode == FinderMode::Insert
    }

    pub fn selected(&self) -> Option<&FinderResult> {
        self.results.get(self.selection)
    }

    pub fn push_char(&mut self, c: char, view: &View) {
        self.query.push(c);
        self.selection = 0;
        self.recompute(view);
    }

    pub fn pop_char(&mut self, view: &View) {
        self.query.pop();
        self.selection = 0;
        self.recompute(view);
    }

    pub fn move_selection(&mut self, forward: bool) {
        let count = self.results.len();
        if count == 0 {
            self.selection = 0;
            return;
        }
        self.selection = if forward {
            (self.selection + 1).min(count - 1)
        } else {
            self.selection.saturating_sub(1)
        };
    }

    pub fn expand(&mut self, view: &View) {
        if !self.is_tree() {
            return;
        }
        let Some(row) = self.results.get(self.selection) else {
            return;
        };
        if row.expanded {
            if self.selection + 1 < self.results.len() {
                self.selection += 1;
            }
            return;
        }
        if row.expandable && self.tree_filter().is_empty() {
            let path = row.tree_path.clone();
            self.expanded.insert(path);
            self.recompute(view);
        }
    }

    pub fn collapse(&mut self, view: &View) {
        if !self.is_tree() {
            return;
        }
        let Some(row) = self.results.get(self.selection) else {
            return;
        };
        if row.expanded && self.tree_filter().is_empty() {
            let path = row.tree_path.clone();
            self.expanded.remove(&path);
            self.recompute(view);
            return;
        }
        if row.depth > 0 {
            let parent_depth = row.depth - 1;
            if let Some(parent_idx) = self.results[..self.selection]
                .iter()
                .rposition(|r| r.depth == parent_depth)
            {
                self.selection = parent_idx;
            }
        }
    }

    pub fn recompute(&mut self, view: &View) {
        self.results = if self.is_tree() {
            let filter = self.tree_filter();
            if filter.is_empty() {
                self.build_tree(view)
            } else {
                self.build_filtered_tree(view, &filter)
            }
        } else {
            self.build_plain(view)
        };
        if self.results.is_empty() {
            self.selection = 0;
        } else {
            self.selection = self.selection.min(self.results.len() - 1);
        }
    }

    fn tree_filter(&self) -> String {
        self.query
            .strip_prefix('.')
            .unwrap_or("")
            .trim()
            .to_lowercase()
    }

    fn build_plain(&self, view: &View) -> Vec<FinderResult> {
        view.graph()
            .find(&self.query)
            .into_iter()
            .map(|hit| {
                let target = Target::from(hit.page);
                let from = hit
                    .path
                    .len()
                    .checked_sub(2)
                    .and_then(|idx| view.node(&Target::from(hit.path[idx])))
                    .map(|parent| parent.name.into_owned())
                    .unwrap_or_default();
                FinderResult {
                    kind: hit.kind,
                    target,
                    name: hit.name.to_string(),
                    from,
                    depth: 0,
                    expandable: false,
                    expanded: false,
                    tree_path: Vec::new(),
                }
            })
            .collect()
    }

    fn build_tree(&self, view: &View) -> Vec<FinderResult> {
        let root = self.tree_root();
        let mut out = Vec::new();
        let mut ancestors = BTreeSet::from([root.clone()]);
        let mut tree_path = Vec::new();
        self.push_tree_children(view, &root, 0, &mut tree_path, &mut ancestors, &mut out);
        out
    }

    fn push_tree_children(
        &self,
        view: &View,
        parent: &Target,
        depth: usize,
        tree_path: &mut Vec<Target>,
        ancestors: &mut BTreeSet<Target>,
        out: &mut Vec<FinderResult>,
    ) {
        let children: Vec<Target> = forward_links(view, parent)
            .into_iter()
            .filter(|t| !ancestors.contains(t))
            .collect();
        for child in children {
            let Some(node) = view.node(&child) else {
                continue;
            };
            tree_path.push(child.clone());
            ancestors.insert(child.clone());

            let expandable = forward_links(view, &child)
                .into_iter()
                .any(|t| !ancestors.contains(&t));
            let expanded = expandable && self.expanded.contains(tree_path);

            out.push(FinderResult {
                target: child.clone(),
                name: node.name.into_owned(),
                kind: view.procedure_kind(&child),
                from: String::new(),
                depth,
                expandable,
                expanded,
                tree_path: tree_path.clone(),
            });

            if expanded {
                self.push_tree_children(view, &child, depth + 1, tree_path, ancestors, out);
            }

            ancestors.remove(&child);
            tree_path.pop();
        }
    }

    fn build_filtered_tree(&self, view: &View, filter: &str) -> Vec<FinderResult> {
        let root = self.tree_root();
        let mut ancestors = BTreeSet::from([root.clone()]);
        let nodes = filtered_subtree(view, &root, filter, &mut ancestors);
        let mut out = Vec::new();
        flatten_filtered(&nodes, 0, &mut out);
        out
    }
}

struct FilteredNode {
    target: Target,
    name: String,
    kind: Option<Kind>,
    expandable: bool,
    children: Vec<FilteredNode>,
}

fn filtered_subtree(
    view: &View,
    parent: &Target,
    filter: &str,
    ancestors: &mut BTreeSet<Target>,
) -> Vec<FilteredNode> {
    let children: Vec<Target> = forward_links(view, parent)
        .into_iter()
        .filter(|t| !ancestors.contains(t))
        .collect();
    let mut kept = Vec::new();
    for child in children {
        let Some(node) = view.node(&child) else {
            continue;
        };
        let name = node.name.into_owned();
        let name_matches = name.to_lowercase().contains(filter);
        ancestors.insert(child.clone());
        let sub = filtered_subtree(view, &child, filter, ancestors);
        let expandable = forward_links(view, &child)
            .into_iter()
            .any(|t| !ancestors.contains(&t));
        ancestors.remove(&child);

        if name_matches || !sub.is_empty() {
            kept.push(FilteredNode {
                kind: view.procedure_kind(&child),
                target: child,
                name,
                expandable,
                children: sub,
            });
        }
    }
    kept
}

fn flatten_filtered(nodes: &[FilteredNode], depth: usize, out: &mut Vec<FinderResult>) {
    for node in nodes {
        let expanded = !node.children.is_empty();
        out.push(FinderResult {
            target: node.target.clone(),
            name: node.name.clone(),
            kind: node.kind,
            from: String::new(),
            depth,
            expandable: node.expandable,
            expanded,
            tree_path: Vec::new(),
        });
        if expanded {
            flatten_filtered(&node.children, depth + 1, out);
        }
    }
}

fn forward_links(view: &View, target: &Target) -> Vec<Target> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let is_data = view.procedure_kind(target) == Some(Kind::Data);
    for item in view.items(target, false) {
        if is_data {
            if !matches!(
                item.kind,
                ItemKind::Nav {
                    kind: NavKind::Parts
                }
            ) {
                continue;
            }
        } else if matches!(
            item.kind,
            ItemKind::Nav {
                kind: NavKind::PartOf | NavKind::AppearsIn
            }
        ) {
            continue;
        }
        for link in item.links {
            if seen.insert(link.target.clone()) {
                out.push(link.target);
            }
        }
    }
    out
}
