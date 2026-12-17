use serde::Serialize;

use crate::map::{Graph, Kind, Map};

const FIND_JSON_VERSION: u32 = 5;

#[derive(Serialize)]
struct FindJson<'a> {
    version: u32,
    query: &'a str,
    pages: Vec<FindPageJson<'a>>,
}

#[derive(Serialize)]
struct FindPageJson<'a> {
    id: &'a str,
    kind: &'static str,
    name: &'a str,
    path: Vec<String>,
}

/// Formats `rosetta find` results for a human reader, returning `(matched, text)`.
pub fn find_human(map: &Map, query: &str) -> (bool, String) {
    let graph = Graph::new(map);
    let hits = graph.find(query);
    let mut text = String::new();
    for hit in &hits {
        let kind = hit.kind.map_or("area", Kind::text);
        let path: Vec<&str> = hit
            .path
            .iter()
            .skip(1)
            .filter_map(|page| graph.page_name(*page))
            .collect();
        text.push_str(&format!(
            "{kind:<9}  {}  {}  {}\n",
            hit.id,
            hit.name,
            path.join(" › ")
        ));
    }
    (!hits.is_empty(), text)
}

/// Formats `rosetta find --json`, returning `(matched, json)`.
pub fn find_json(map: &Map, query: &str) -> (bool, String) {
    let graph = Graph::new(map);
    let hits = graph.find(query);
    let pages = hits
        .iter()
        .map(|hit| FindPageJson {
            id: hit.id,
            kind: hit.kind.map_or("area", Kind::text),
            name: hit.name,
            path: hit
                .path
                .iter()
                .skip(1)
                .filter_map(|page| graph.page_name(*page).map(str::to_string))
                .collect(),
        })
        .collect::<Vec<_>>();
    let matched = !pages.is_empty();
    let document = FindJson {
        version: FIND_JSON_VERSION,
        query,
        pages,
    };
    let mut text = match serde_json::to_string_pretty(&document) {
        Ok(text) => text,
        Err(error) => unreachable!("find structs hold only strings and integers: {error}"),
    };
    text.push('\n');
    (matched, text)
}
