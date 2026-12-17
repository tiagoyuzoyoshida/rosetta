use std::path::Path;

use crate::anchor::{set_sources, LineSpan};
use crate::map::Map;

use super::hash::parse_lines;

/// Parses `<path>:<start>:<end>` by splitting on the last two `:`.
pub fn parse_span_arg(text: &str) -> Result<(String, LineSpan), String> {
    let malformed = || "expected <path>:<start>:<end>, for example src/main.rs:12:40".to_string();
    let (rest, end) = text.rsplit_once(':').ok_or_else(malformed)?;
    let (path, start) = rest.rsplit_once(':').ok_or_else(malformed)?;
    if path.is_empty() {
        return Err(malformed());
    }
    let span = parse_lines(&format!("{start}:{end}"))?;
    Ok((path.to_string(), span))
}

/// Anchors `id` to `spans`, or removes its anchors when `remove` is true.
pub fn anchor(
    repo_root: &Path,
    map: &Map,
    id: &str,
    spans: &[String],
    remove: bool,
) -> Result<String, String> {
    if remove {
        if !spans.is_empty() {
            return Err("--remove cannot be used with spans".to_string());
        }
        set_sources(repo_root, id, None).map_err(|error| error.to_string())?;
        return Ok(format!("Removed the anchors of {id}.\n"));
    }

    if spans.is_empty() {
        return Err("expected at least one <path>:<start>:<end> or --remove".to_string());
    }
    if !map.procedure_ids().contains(id) {
        return Err(format!("unknown page \"{id}\""));
    }

    let mut parsed = Vec::with_capacity(spans.len());
    for raw in spans {
        parsed.push(parse_span_arg(raw)?);
    }

    let written = set_sources(repo_root, id, Some(parsed)).map_err(|error| error.to_string())?;
    let summary = written
        .iter()
        .map(|source| {
            format!(
                "{} {}-{}",
                source.path,
                source.span.start_line(),
                source.span.end_line()
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    Ok(format!("Anchored {id}: {summary}\n"))
}
