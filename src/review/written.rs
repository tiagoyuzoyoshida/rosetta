use std::collections::HashMap;

use crate::map::{Procedure, Step};

use super::correct::{split_words, Corrected, CorrectedStep, Mark, Word};

/// Splits `corrections.md` into `page ID -> trimmed body` sections by `## <page ID>` headings.
pub fn parse_corrections(text: &str) -> HashMap<String, String> {
    let mut sections = HashMap::new();
    let mut current_id: Option<String> = None;
    let mut current_lines: Vec<&str> = Vec::new();

    for line in text.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some(id) = line.strip_prefix("## ") {
            if let Some(prev_id) = current_id.take() {
                sections.insert(prev_id, current_lines.join("\n").trim().to_string());
                current_lines.clear();
            }
            let id = id.trim();
            if !id.is_empty() {
                current_id = Some(id.to_string());
            }
        } else if current_id.is_some() {
            current_lines.push(line);
        }
    }

    if let Some(prev_id) = current_id {
        sections.insert(prev_id, current_lines.join("\n").trim().to_string());
    }

    sections
}

/// Parses one page's correction section and verifies that projecting it to `before` and `after`
/// reproduces their summary and step/part words exactly. Returns `None` on any mismatch or syntax error.
pub fn written_corrected(body: &str, before: &Procedure, after: &Procedure) -> Option<Corrected> {
    let mut lines = body
        .lines()
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .peekable();
    while lines.peek().is_some_and(|l| l.trim().is_empty()) {
        lines.next();
    }

    let mut summary_lines = Vec::new();
    while let Some(&line) = lines.peek() {
        if line.trim().is_empty() {
            break;
        }
        if !summary_lines.is_empty() && looks_like_item_line(line) {
            break;
        }
        summary_lines.push(line.trim());
        lines.next();
    }

    let summary_text = summary_lines.join(" ");
    let summary = parse_marked_words(&summary_text)?;

    let mut tree = CorrectedStepTree::default();
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let (indent, step) = parse_step_line(line)?;
        tree.push(indent, step);
    }
    let steps = tree.finish();

    let corrected = Corrected { summary, steps };
    if !words_match(&corrected.summary, Mark::Added, &before.summary)
        || !words_match(&corrected.summary, Mark::Removed, &after.summary)
    {
        return None;
    }
    if !steps_match(&corrected.steps, Mark::Added, &before.steps)
        || !steps_match(&corrected.steps, Mark::Removed, &after.steps)
    {
        return None;
    }

    Some(corrected)
}

fn looks_like_item_line(line: &str) -> bool {
    let trimmed = line.trim_start_matches(' ');
    strip_item_prefix(trimmed).is_some()
        || whole_wrapped(trimmed).is_some_and(|(_, inner)| strip_item_prefix(inner).is_some())
}

fn strip_item_prefix(s: &str) -> Option<&str> {
    if let Some(rest) = s.strip_prefix("- ") {
        return Some(rest.trim());
    }
    let after_digits = s.trim_start_matches(|c: char| c.is_ascii_digit());
    if after_digits.len() < s.len() {
        if let Some(rest) = after_digits.strip_prefix(". ") {
            return Some(rest.trim());
        }
    }
    None
}

fn parse_step_line(line: &str) -> Option<(usize, CorrectedStep)> {
    let trimmed = line.trim_start_matches(' ');
    let indent = line.len() - trimmed.len();
    let trimmed = trimmed.trim_end();

    if let Some(after_prefix) = strip_item_prefix(trimmed) {
        if let Some((mark, inner)) = whole_wrapped(after_prefix) {
            return Some((
                indent,
                CorrectedStep {
                    mark,
                    words: split_words(inner)
                        .into_iter()
                        .map(|text| Word { text, mark })
                        .collect(),
                    steps: Vec::new(),
                },
            ));
        }
        let words = parse_marked_words(after_prefix)?;
        return Some((
            indent,
            CorrectedStep {
                mark: Mark::Same,
                words,
                steps: Vec::new(),
            },
        ));
    }

    if let Some((mark, inner)) = whole_wrapped(trimmed) {
        let content = strip_item_prefix(inner).unwrap_or(inner);
        return Some((
            indent,
            CorrectedStep {
                mark,
                words: split_words(content)
                    .into_iter()
                    .map(|text| Word { text, mark })
                    .collect(),
                steps: Vec::new(),
            },
        ));
    }

    None
}

fn whole_wrapped(s: &str) -> Option<(Mark, &str)> {
    let (mark, inner) = if let Some(inner) = s.strip_prefix("[-").and_then(|r| r.strip_suffix("-]"))
    {
        (Mark::Removed, inner)
    } else {
        let inner = s.strip_prefix("{+").and_then(|r| r.strip_suffix("+}"))?;
        (Mark::Added, inner)
    };
    if contains_marker(inner) {
        return None;
    }
    Some((mark, inner.trim()))
}

fn contains_marker(s: &str) -> bool {
    s.contains("[-") || s.contains("-]") || s.contains("{+") || s.contains("+}")
}

#[derive(Clone, Copy)]
enum MarkerKind {
    OpenRemoved,
    CloseRemoved,
    OpenAdded,
    CloseAdded,
}

fn find_next_marker(s: &str) -> Option<(usize, MarkerKind)> {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        let pair = [bytes[i], bytes[i + 1]];
        let kind = match &pair {
            b"[-" => Some(MarkerKind::OpenRemoved),
            b"-]" => Some(MarkerKind::CloseRemoved),
            b"{+" => Some(MarkerKind::OpenAdded),
            b"+}" => Some(MarkerKind::CloseAdded),
            _ => None,
        };
        if let Some(kind) = kind {
            return Some((i, kind));
        }
        i += 1;
    }
    None
}

fn parse_marked_words(s: &str) -> Option<Vec<Word>> {
    let mut words = Vec::new();
    let mut state = Mark::Same;
    let mut rest = s;

    while let Some((at, kind)) = find_next_marker(rest) {
        let seg = &rest[..at];
        for text in split_words(seg) {
            words.push(Word { text, mark: state });
        }
        rest = &rest[at + 2..];
        state = match (state, kind) {
            (Mark::Same, MarkerKind::OpenRemoved) => Mark::Removed,
            (Mark::Same, MarkerKind::OpenAdded) => Mark::Added,
            (Mark::Removed, MarkerKind::CloseRemoved) => Mark::Same,
            (Mark::Added, MarkerKind::CloseAdded) => Mark::Same,
            _ => return None,
        };
    }

    if state != Mark::Same {
        return None;
    }

    for text in split_words(rest) {
        words.push(Word {
            text,
            mark: Mark::Same,
        });
    }

    Some(words)
}

fn words_match(words: &[Word], drop_mark: Mark, expected: &str) -> bool {
    let projected: Vec<&str> = words
        .iter()
        .filter(|w| w.mark != drop_mark)
        .map(|w| w.text.as_str())
        .collect();
    let target = split_words(expected);
    projected.len() == target.len() && projected.iter().zip(&target).all(|(a, b)| a == b)
}

fn steps_match(corrected: &[CorrectedStep], drop_mark: Mark, expected: &[Step]) -> bool {
    let mut idx = 0;
    for c in corrected {
        if c.mark == drop_mark {
            continue;
        }
        let Some(exp) = expected.get(idx) else {
            return false;
        };
        if !words_match(&c.words, drop_mark, &exp.text) {
            return false;
        }
        if !steps_match(&c.steps, drop_mark, &exp.steps) {
            return false;
        }
        idx += 1;
    }
    idx == expected.len()
}

#[derive(Default)]
struct CorrectedStepTree {
    done: Vec<CorrectedStep>,
    open: Vec<(usize, CorrectedStep)>,
}

impl CorrectedStepTree {
    fn push(&mut self, indent: usize, step: CorrectedStep) {
        let is_child = self.open.last().is_some_and(|&(open, _)| indent > open);
        if !is_child {
            while self.open.last().is_some_and(|&(open, _)| open > indent) {
                self.close_last();
            }
            self.close_last();
        }
        self.open.push((indent, step));
    }

    fn close_last(&mut self) {
        let Some((_, step)) = self.open.pop() else {
            return;
        };
        match self.open.last_mut() {
            Some((_, parent)) => parent.steps.push(step),
            None => self.done.push(step),
        }
    }

    fn finish(&mut self) -> Vec<CorrectedStep> {
        while !self.open.is_empty() {
            self.close_last();
        }
        std::mem::take(&mut self.done)
    }
}
