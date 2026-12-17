use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::anchor::Status;
pub use crate::map::plain_text;
use crate::map::{inline, Area, Child, Graph, Inline, Kind, PageRef, Procedure, Step};

use super::load::Snapshot;

const SYSTEM_NAME: &str = "System";

/// A screen of the zoom TUI: the system, an area, or a procedure.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    System,
    Review,
    Area(String),
    Procedure(String),
    Removed(String),
}

impl From<PageRef<'_>> for Target {
    fn from(page: PageRef<'_>) -> Self {
        match page {
            PageRef::System => Target::System,
            PageRef::Area(id) => Target::Area(id.to_string()),
            PageRef::Procedure(id) => Target::Procedure(id.to_string()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavKind {
    Parts,
    PartOf,
    AppearsIn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub target: Target,
    pub text: String,
    pub kind: Option<Kind>,
    pub status: Option<Status>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemKind {
    Child(Target),
    Summary {
        text: String,
    },
    Step {
        /// The display path of the step: `2`, `2.1`.
        number: String,
        /// The step text as written, with its markup.
        text: String,
    },
    Nav {
        kind: NavKind,
    },
}

/// A line the cursor can stand on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub kind: ItemKind,
    pub links: Vec<Link>,
}

impl Item {
    pub fn link(&self, index: usize) -> Option<&Link> {
        self.links.get(index)
    }

    pub fn opens(&self, index: usize) -> Option<&Target> {
        self.links.get(index).map(|link| &link.target)
    }
}

/// The rolled-up status of every screen.
pub type Rollup = BTreeMap<Target, Status>;

/// The text of a screen above its items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node<'a> {
    pub name: Cow<'a, str>,
    /// A procedure's summary is its one paragraph, unless it is empty.
    pub paragraphs: Vec<Cow<'a, str>>,
}

/// Read-only access to the map as screens and items.
pub struct View<'a> {
    snapshot: &'a Snapshot,
    graph: Graph<'a>,
    areas: BTreeMap<&'a str, &'a Area>,
    rollup: &'a Rollup,
}

impl<'a> View<'a> {
    pub fn new(snapshot: &'a Snapshot, rollup: &'a Rollup) -> View<'a> {
        let mut areas = BTreeMap::new();
        collect_areas(&snapshot.map.areas, &mut areas);
        View {
            snapshot,
            graph: Graph::new(&snapshot.map),
            areas,
            rollup,
        }
    }

    pub fn graph(&self) -> &Graph<'a> {
        &self.graph
    }

    pub fn exists(&self, target: &Target) -> bool {
        match target {
            Target::System | Target::Review => true,
            Target::Area(id) => self.areas.contains_key(id.as_str()),
            Target::Procedure(id) => self.graph.procedure(id).is_some(),
            Target::Removed(_) => false,
        }
    }

    pub fn node(&self, target: &Target) -> Option<Node<'a>> {
        match target {
            Target::System => Some(system_node(self.snapshot.map.system.as_ref())),
            Target::Review => Some(Node {
                name: Cow::Borrowed("Review"),
                paragraphs: Vec::new(),
            }),
            Target::Area(id) => self.areas.get(id.as_str()).map(|area| area_node(area)),
            Target::Procedure(id) => self.graph.procedure(id).map(procedure_node),
            Target::Removed(_) => None,
        }
    }

    /// The rolled-up status of a screen. A target that does not exist is FRESH.
    pub fn status(&self, target: &Target) -> Status {
        self.rollup.get(target).copied().unwrap_or(Status::Fresh)
    }

    /// The status of a procedure's own anchors, where no anchors is PENDING. `None` for the
    /// system and areas, which have no anchors.
    pub fn own_status(&self, target: &Target) -> Option<Status> {
        let Target::Procedure(id) = target else {
            return None;
        };
        Some(own_status(&own_statuses(self.snapshot), id))
    }

    /// Procedures by their own status: (fresh, stale, broken). An unanchored procedure is pending.
    pub fn summary(&self) -> (usize, usize, usize) {
        let own = own_statuses(self.snapshot);
        let count = |status| {
            self.snapshot
                .map
                .procedure_ids()
                .iter()
                .filter(|id| own_status(&own, id) == status)
                .count()
        };
        (
            count(Status::Fresh),
            count(Status::Stale),
            count(Status::Broken),
        )
    }

    /// The lines of a screen, in reading order, with `drift_only` keeping only the summary and
    /// lines with an out-of-date or broken link.
    pub fn items(&self, target: &Target, drift_only: bool) -> Vec<Item> {
        let items = match target {
            Target::System => self.child_items(None),
            Target::Review | Target::Removed(_) => Vec::new(),
            Target::Area(id) => self.child_items(Some(id)),
            Target::Procedure(id) => self.procedure_items(id),
        };
        items
            .into_iter()
            .filter(|item| {
                !drift_only
                    || matches!(item.kind, ItemKind::Summary { .. })
                    || item
                        .links
                        .iter()
                        .any(|link| matches!(link.status, Some(Status::Stale | Status::Broken)))
            })
            .collect()
    }

    pub fn kind_label(&self, target: &Target) -> Option<&'static str> {
        let kind_name = |kind| match kind {
            Kind::Entry => "entry point",
            Kind::Operation => "operation",
            Kind::Data => "data",
        };
        match target {
            Target::System | Target::Review | Target::Removed(_) => None,
            Target::Area(_) => Some("area"),
            Target::Procedure(id) => self.graph.procedure(id).map(|p| kind_name(p.kind)),
        }
    }

    fn child_items(&self, area_id: Option<&str>) -> Vec<Item> {
        self.graph
            .children(area_id)
            .into_iter()
            .map(|child| {
                let (target, text, kind) = match child {
                    Child::Area(area) => (Target::Area(area.id.clone()), area.name.clone(), None),
                    Child::Procedure(procedure) => (
                        Target::Procedure(procedure.id.clone()),
                        procedure.name.clone(),
                        Some(procedure.kind),
                    ),
                };
                let status = Some(self.status(&target));
                Item {
                    kind: ItemKind::Child(target.clone()),
                    links: vec![Link {
                        target,
                        text,
                        kind,
                        status,
                    }],
                }
            })
            .collect()
    }

    fn procedure_items(&self, id: &str) -> Vec<Item> {
        let Some(procedure) = self.graph.procedure(id) else {
            return Vec::new();
        };
        let mut items = Vec::new();
        let summary_links = self.inline_links(&procedure.summary);
        if !summary_links.is_empty() {
            items.push(Item {
                kind: ItemKind::Summary {
                    text: procedure.summary.clone(),
                },
                links: summary_links,
            });
        }
        if procedure.kind == Kind::Data {
            let parts_links: Vec<Link> = procedure
                .steps
                .iter()
                .flat_map(|step| self.inline_links(&step.text))
                .collect();
            if !parts_links.is_empty() {
                items.push(Item {
                    kind: ItemKind::Nav {
                        kind: NavKind::Parts,
                    },
                    links: parts_links,
                });
            }
            let part_of_links = self.procedure_links(self.graph.part_of(id));
            if !part_of_links.is_empty() {
                items.push(Item {
                    kind: ItemKind::Nav {
                        kind: NavKind::PartOf,
                    },
                    links: part_of_links,
                });
            }
        } else {
            self.push_steps(&procedure.steps, "", &mut items);
        }
        if matches!(procedure.kind, Kind::Operation | Kind::Data) {
            let appears_links = self.procedure_links(self.graph.appears_in(id));
            if !appears_links.is_empty() {
                items.push(Item {
                    kind: ItemKind::Nav {
                        kind: NavKind::AppearsIn,
                    },
                    links: appears_links,
                });
            }
        }
        items
    }

    fn inline_links(&self, text: &str) -> Vec<Link> {
        inline(text)
            .into_iter()
            .filter_map(|run| match run {
                Inline::Link { text, target } => {
                    let proc = self.graph.procedure(&target)?;
                    let target = Target::Procedure(proc.id.clone());
                    Some(Link {
                        status: Some(self.status(&target)),
                        kind: Some(proc.kind),
                        text,
                        target,
                    })
                }
                _ => None,
            })
            .collect()
    }

    fn procedure_links(&self, procedures: Vec<&Procedure>) -> Vec<Link> {
        procedures
            .into_iter()
            .map(|proc| {
                let target = Target::Procedure(proc.id.clone());
                Link {
                    status: Some(self.status(&target)),
                    kind: Some(proc.kind),
                    text: proc.name.clone(),
                    target,
                }
            })
            .collect()
    }

    fn push_steps(&self, steps: &[Step], prefix: &str, items: &mut Vec<Item>) {
        for (position, step) in steps.iter().enumerate() {
            let number = format!("{prefix}{}", position + 1);
            items.push(Item {
                kind: ItemKind::Step {
                    number: number.clone(),
                    text: step.text.clone(),
                },
                links: self.inline_links(&step.text),
            });
            self.push_steps(&step.steps, &format!("{number}."), items);
        }
    }

    /// The shortest path from the system to `goal`, ties broken by screen order. A procedure
    /// no link leads to falls back to the path of its area.
    pub fn canonical_path(&self, goal: &Target) -> Vec<Target> {
        let page = match goal {
            Target::System => PageRef::System,
            Target::Review | Target::Removed(_) => return vec![goal.clone()],
            Target::Area(id) => PageRef::Area(id),
            Target::Procedure(id) => PageRef::Procedure(id),
        };
        self.graph
            .canonical_path(page)
            .into_iter()
            .map(Target::from)
            .collect()
    }

    pub fn procedure_kind(&self, target: &Target) -> Option<Kind> {
        match target {
            Target::Procedure(id) => self.graph.procedure(id).map(|p| p.kind),
            _ => None,
        }
    }

    /// Every area and procedure in map order: each area followed by its procedures
    /// and its sub-areas, then data.
    pub fn all_pages(&self) -> Vec<Target> {
        self.graph
            .all_pages()
            .into_iter()
            .map(Target::from)
            .collect()
    }
}

/// The rolled-up status of every screen, each procedure counted once through links:
/// - a procedure is the worst own status among the procedures reachable from it, where an
///   unanchored procedure is PENDING;
/// - an area is the worst of its children, and the system the worst of its areas;
/// - an empty area or system is FRESH.
pub fn rollup(snapshot: &Snapshot) -> Rollup {
    let unrated = Rollup::new();
    let view = View::new(snapshot, &unrated);
    let own = own_statuses(snapshot);
    let mut rollup = Rollup::new();
    for id in snapshot.map.procedure_ids() {
        let status = view
            .graph
            .reachable_from(&id)
            .iter()
            .map(|reached| own_status(&own, reached))
            .max()
            .unwrap_or(Status::Fresh);
        rollup.insert(Target::Procedure(id), status);
    }
    let system = snapshot
        .map
        .areas
        .iter()
        .map(|area| settle_area(&view, area, &mut rollup))
        .max()
        .unwrap_or(Status::Fresh);
    rollup.insert(Target::System, system);
    rollup
}

fn settle_area(view: &View, area: &Area, rollup: &mut Rollup) -> Status {
    let status = view
        .graph
        .children(Some(&area.id))
        .into_iter()
        .map(|child| match child {
            Child::Area(sub_area) => settle_area(view, sub_area, rollup),
            Child::Procedure(procedure) => rollup
                .get(&Target::Procedure(procedure.id.clone()))
                .copied()
                .unwrap_or(Status::Fresh),
        })
        .max()
        .unwrap_or(Status::Fresh);
    rollup.insert(Target::Area(area.id.clone()), status);
    status
}

fn own_statuses(snapshot: &Snapshot) -> BTreeMap<&str, Status> {
    snapshot
        .report
        .procedures
        .iter()
        .map(|check| (check.id.as_str(), check.status))
        .collect()
}

fn own_status(own: &BTreeMap<&str, Status>, id: &str) -> Status {
    own.get(id).copied().unwrap_or(Status::Pending)
}

fn collect_areas<'a>(areas: &'a [Area], found: &mut BTreeMap<&'a str, &'a Area>) {
    for area in areas {
        found.insert(&area.id, area);
        collect_areas(&area.areas, found);
    }
}

fn system_node(system: Option<&crate::map::System>) -> Node<'_> {
    match system {
        Some(system) => Node {
            name: Cow::Borrowed(&system.name),
            paragraphs: system
                .paragraphs
                .iter()
                .map(|p| Cow::Borrowed(p.as_str()))
                .collect(),
        },
        None => Node {
            name: Cow::Borrowed(SYSTEM_NAME),
            paragraphs: Vec::new(),
        },
    }
}

fn area_node(area: &Area) -> Node<'_> {
    Node {
        name: Cow::Borrowed(&area.name),
        paragraphs: area
            .paragraphs
            .iter()
            .map(|p| Cow::Borrowed(p.as_str()))
            .collect(),
    }
}

fn procedure_node(procedure: &Procedure) -> Node<'_> {
    Node {
        name: Cow::Borrowed(&procedure.name),
        paragraphs: Some(procedure.summary.as_str())
            .filter(|summary| !summary.is_empty())
            .map(Cow::Borrowed)
            .into_iter()
            .collect(),
    }
}
