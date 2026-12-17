use std::collections::BTreeSet;

use serde::Serialize;

use super::check::Checked;
use crate::anchor::Status;
use crate::map::{Graph, Kind, PageRef, Step};

const SHOW_JSON_VERSION: u32 = 5;

#[derive(Serialize)]
struct ShowJson<'a> {
    version: u32,
    id: &'a str,
    kind: &'static str,
    name: &'a str,
    path: Vec<String>,
    summary: &'a str,
    steps: Vec<StepJson<'a>>,
    parts: Vec<&'a str>,
    links: Vec<LinkJson<'a>>,
    part_of: Vec<&'a str>,
    appears_in: Vec<&'a str>,
    status: &'static str,
    sources: Vec<SourceJson<'a>>,
}

#[derive(Serialize)]
struct StepJson<'a> {
    text: &'a str,
    steps: Vec<StepJson<'a>>,
}

#[derive(Serialize)]
struct LinkJson<'a> {
    id: &'a str,
    kind: &'static str,
    name: &'a str,
}

#[derive(Serialize)]
struct SourceJson<'a> {
    path: &'a str,
    start_line: usize,
    end_line: usize,
    status: &'static str,
}

impl<'a> From<&'a Step> for StepJson<'a> {
    fn from(step: &'a Step) -> Self {
        StepJson {
            text: &step.text,
            steps: step.steps.iter().map(StepJson::from).collect(),
        }
    }
}

/// Formats `rosetta show <ID>` for a human reader. Returns `None` when `id` is unknown.
pub fn show_human(checked: &Checked, id: &str) -> Option<String> {
    let graph = Graph::new(&checked.map);
    let procedure = graph.procedure(id)?;
    let path = graph.canonical_path_names(PageRef::Procedure(&procedure.id));
    let links = resolved_links(&graph, &procedure.id);
    let part_of = graph.part_of(&procedure.id);
    let appears_in = graph.appears_in(&procedure.id);
    let (status, sources) = procedure_status(checked, &procedure.id);

    let mut text = String::new();
    text.push_str(&format!("{} ({})\n", procedure.name, procedure.kind.text()));
    text.push_str(&format!("Path: {}\n", path.join(" › ")));
    if !procedure.summary.is_empty() {
        text.push('\n');
        text.push_str(&procedure.summary);
        text.push('\n');
    }

    if procedure.kind == Kind::Data {
        if !procedure.steps.is_empty() {
            text.push_str("\nParts:\n");
            for part in &procedure.steps {
                text.push_str(&format!("  - {}\n", part.text));
            }
        }
    } else if !procedure.steps.is_empty() {
        text.push('\n');
        write_steps(&mut text, &procedure.steps, 0);
    }

    if !links.is_empty() {
        text.push_str("\nLinks:\n");
        for link in &links {
            text.push_str(&format!("  {}  {}  {}\n", link.id, link.kind, link.name));
        }
    }
    if !part_of.is_empty() {
        text.push_str("\nPart of:\n");
        for parent in &part_of {
            text.push_str(&format!("  {}\n", parent.id));
        }
    }
    if !appears_in.is_empty() {
        text.push_str("\nAppears in:\n");
        for caller in &appears_in {
            text.push_str(&format!("  {}\n", caller.id));
        }
    }
    text.push_str(&format!("\nStatus: {}\n", status.text()));
    if !sources.is_empty() {
        text.push_str("Sources:\n");
        for source in &sources {
            text.push_str(&format!(
                "  {}:{}-{} {}\n",
                source.path, source.start_line, source.end_line, source.status
            ));
        }
    }
    Some(text)
}

/// Formats `rosetta show <ID> --json`. Returns `None` when `id` is unknown.
pub fn show_json(checked: &Checked, id: &str) -> Option<String> {
    let graph = Graph::new(&checked.map);
    let procedure = graph.procedure(id)?;
    let (status, sources) = procedure_status(checked, &procedure.id);
    let (steps, parts) = if procedure.kind == Kind::Data {
        let parts = procedure
            .steps
            .iter()
            .flat_map(|step| step.links.iter().map(String::as_str))
            .collect();
        (Vec::new(), parts)
    } else {
        (
            procedure.steps.iter().map(StepJson::from).collect(),
            Vec::new(),
        )
    };
    let document = ShowJson {
        version: SHOW_JSON_VERSION,
        id: &procedure.id,
        kind: procedure.kind.text(),
        name: &procedure.name,
        path: graph.canonical_path_names(PageRef::Procedure(&procedure.id)),
        summary: &procedure.summary,
        steps,
        parts,
        links: resolved_links(&graph, &procedure.id),
        part_of: graph
            .part_of(&procedure.id)
            .into_iter()
            .map(|p| p.id.as_str())
            .collect(),
        appears_in: graph
            .appears_in(&procedure.id)
            .into_iter()
            .map(|p| p.id.as_str())
            .collect(),
        status: status.text(),
        sources,
    };
    let mut text = match serde_json::to_string_pretty(&document) {
        Ok(text) => text,
        Err(error) => unreachable!("show structs hold only strings and integers: {error}"),
    };
    text.push('\n');
    Some(text)
}

fn write_steps(text: &mut String, steps: &[Step], depth: usize) {
    let indent = "   ".repeat(depth);
    for (index, step) in steps.iter().enumerate() {
        text.push_str(&format!("{indent}{}. {}\n", index + 1, step.text));
        write_steps(text, &step.steps, depth + 1);
    }
}

fn resolved_links<'a>(graph: &Graph<'a>, id: &str) -> Vec<LinkJson<'a>> {
    let mut seen = BTreeSet::new();
    graph
        .links_from(id)
        .into_iter()
        .filter_map(|target| {
            let proc = graph.procedure(&target)?;
            if !seen.insert(proc.id.as_str()) {
                return None;
            }
            Some(LinkJson {
                id: &proc.id,
                kind: proc.kind.text(),
                name: &proc.name,
            })
        })
        .collect()
}

fn procedure_status<'a>(checked: &'a Checked, id: &str) -> (Status, Vec<SourceJson<'a>>) {
    match checked.report.procedures.iter().find(|p| p.id == id) {
        Some(proc) => (
            proc.status,
            proc.sources
                .iter()
                .map(|source| SourceJson {
                    path: &source.source.path,
                    start_line: source.source.span.start_line(),
                    end_line: source.source.span.end_line(),
                    status: source.status.status().text(),
                })
                .collect(),
        ),
        None => (Status::Broken, Vec::new()),
    }
}
