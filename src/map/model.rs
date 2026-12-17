use std::collections::BTreeSet;

use super::swarm::SwarmSection;

/// The whole map. `system` is `None` when `system.md` is missing or has no heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Map {
    pub system: Option<System>,
    pub areas: Vec<Area>,
    pub data: Vec<Procedure>,
    pub swarm: Option<Vec<SwarmSection>>,
    pub problems: Vec<Problem>,
}

impl Map {
    /// True when `system.md` still holds the init template heading.
    pub fn is_waiting(&self) -> bool {
        self.system
            .as_ref()
            .is_some_and(|system| system.name == crate::setup::init::TEMPLATE_NAME)
    }

    /// Every procedure ID in the tree (entry points, operations, and data), sorted.
    pub fn procedure_ids(&self) -> BTreeSet<String> {
        let mut ids = BTreeSet::new();
        collect_procedure_ids(&self.areas, &mut ids);
        ids.extend(self.data.iter().map(|procedure| procedure.id.clone()));
        ids
    }
}

fn collect_procedure_ids(areas: &[Area], ids: &mut BTreeSet<String>) {
    for area in areas {
        ids.extend(area.procedures.iter().map(|procedure| procedure.id.clone()));
        collect_procedure_ids(&area.areas, ids);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct System {
    pub name: String,
    pub paragraphs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Area {
    /// Path under `areas/` without `.md`, e.g. `training/trainer`.
    pub id: String,
    /// The `# ` heading text.
    pub name: String,
    /// Repository-relative, e.g. `.rosetta/areas/training/trainer.md`.
    pub file: String,
    pub paragraphs: Vec<String>,
    pub procedures: Vec<Procedure>,
    /// Sub-areas, ordered by file name.
    pub areas: Vec<Area>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Entry,
    Operation,
    Data,
}

impl Kind {
    pub fn text(self) -> &'static str {
        match self {
            Kind::Entry => "entry",
            Kind::Operation => "operation",
            Kind::Data => "data",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Procedure {
    /// `<area id>/<slug>` or `data/<slug>`.
    pub id: String,
    /// The `## ` heading text.
    pub name: String,
    /// Repository-relative, e.g. `.rosetta/areas/firewall.md` or `.rosetta/data/network.md`.
    pub file: String,
    /// Line of the `## ` heading.
    pub line: usize,
    pub summary: String,
    /// Numbered steps, or for data its bulleted parts.
    pub steps: Vec<Step>,
    pub kind: Kind,
}

impl Procedure {
    /// Every link target in `summary`, in order.
    pub fn summary_links(&self) -> Vec<String> {
        link_targets(&self.summary)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub text: String,
    pub line: usize,
    /// Every link target in `text`, in order.
    pub links: Vec<String>,
    pub steps: Vec<Step>,
}

/// A rule violation. `file` is repository-relative; `line` is 1-based, and 0 means the file as a whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub file: String,
    pub line: usize,
    pub message: String,
}

/// One piece of inline text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    Plain(String),
    Term(String),
    /// `[text](target)`, where `target` is a procedure ID.
    Link {
        text: String,
        target: String,
    },
}

/// Splits text into plain runs, backticked domain terms (without the backticks), and
/// links. An unclosed backtick and the text after it stay plain, and so does a
/// malformed link.
pub fn inline(text: &str) -> Vec<Inline> {
    let mut runs = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(['`', '[']) {
        plain.push_str(&rest[..at]);
        let marked = &rest[at..];
        if let Some(after_open) = marked.strip_prefix('`') {
            let Some((term, after_close)) = after_open.split_once('`') else {
                rest = marked;
                break;
            };
            flush_plain(&mut plain, &mut runs);
            runs.push(Inline::Term(term.to_string()));
            rest = after_close;
        } else if let Some((link, after_link)) = parse_link(marked) {
            flush_plain(&mut plain, &mut runs);
            runs.push(link);
            rest = after_link;
        } else {
            plain.push('[');
            rest = &marked[1..];
        }
    }
    plain.push_str(rest);
    flush_plain(&mut plain, &mut runs);
    runs
}

fn flush_plain(plain: &mut String, runs: &mut Vec<Inline>) {
    if !plain.is_empty() {
        runs.push(Inline::Plain(std::mem::take(plain)));
    }
}

/// Parses `[text](target)` at the start of `text`, returning the link and what follows.
fn parse_link(text: &str) -> Option<(Inline, &str)> {
    let (link_text, after_text) = text.strip_prefix('[')?.split_once("](")?;
    let (target, rest) = after_text.split_once(')')?;
    let is_target = !target.is_empty()
        && target
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '/');
    if link_text.is_empty() || link_text.contains(['[', ']']) || !is_target {
        return None;
    }
    let link = Inline::Link {
        text: link_text.to_string(),
        target: target.to_string(),
    };
    Some((link, rest))
}

/// Every link target in `text`, in order.
pub fn link_targets(text: &str) -> Vec<String> {
    inline(text)
        .into_iter()
        .filter_map(|run| match run {
            Inline::Link { target, .. } => Some(target),
            Inline::Plain(_) | Inline::Term(_) => None,
        })
        .collect()
}

/// Text with its link markup removed: the link text stays, the target goes.
pub fn plain_text(text: &str) -> String {
    inline(text)
        .into_iter()
        .map(|run| match run {
            Inline::Plain(plain) => plain,
            Inline::Link { text, .. } => text,
            Inline::Term(term) => format!("`{term}`"),
        })
        .collect()
}

/// The slug of a heading: lowercase ASCII letters and digits are kept, every run
/// of other characters becomes one `-`, and leading and trailing `-` are trimmed.
pub fn slug(name: &str) -> String {
    let mut slug = String::new();
    let mut separator_pending = false;
    for character in name.chars() {
        if character.is_ascii_alphanumeric() {
            if separator_pending && !slug.is_empty() {
                slug.push('-');
            }
            separator_pending = false;
            slug.push(character.to_ascii_lowercase());
        } else {
            separator_pending = true;
        }
    }
    slug
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_parses_multiple_links_in_one_sentence() {
        let text = "Look up [its connection](firewall/connection-tracking/look-up-a-connection) in the [connection table](data/connection-table) for the [packet](data/packet).";
        assert_eq!(
            inline(text),
            vec![
                Inline::Plain("Look up ".to_string()),
                Inline::Link {
                    text: "its connection".to_string(),
                    target: "firewall/connection-tracking/look-up-a-connection".to_string(),
                },
                Inline::Plain(" in the ".to_string()),
                Inline::Link {
                    text: "connection table".to_string(),
                    target: "data/connection-table".to_string(),
                },
                Inline::Plain(" for the ".to_string()),
                Inline::Link {
                    text: "packet".to_string(),
                    target: "data/packet".to_string(),
                },
                Inline::Plain(".".to_string()),
            ]
        );
        assert_eq!(
            link_targets(text),
            vec![
                "firewall/connection-tracking/look-up-a-connection",
                "data/connection-table",
                "data/packet",
            ]
        );
    }

    #[test]
    fn procedure_ids_includes_data_ids() {
        let map = Map {
            system: None,
            areas: vec![Area {
                id: "firewall".to_string(),
                name: "Firewall".to_string(),
                file: ".rosetta/areas/firewall.md".to_string(),
                paragraphs: Vec::new(),
                procedures: vec![Procedure {
                    id: "firewall/filter".to_string(),
                    name: "Filter".to_string(),
                    file: ".rosetta/areas/firewall.md".to_string(),
                    line: 5,
                    summary: "When a [packet](data/packet) arrives.".to_string(),
                    steps: Vec::new(),
                    kind: Kind::Entry,
                }],
                areas: Vec::new(),
            }],
            data: vec![Procedure {
                id: "data/packet".to_string(),
                name: "Packet".to_string(),
                file: ".rosetta/data/network.md".to_string(),
                line: 3,
                summary: "An IP packet.".to_string(),
                steps: Vec::new(),
                kind: Kind::Data,
            }],
            swarm: None,
            problems: Vec::new(),
        };
        assert_eq!(
            map.procedure_ids(),
            BTreeSet::from(["data/packet".to_string(), "firewall/filter".to_string()])
        );
    }
}
