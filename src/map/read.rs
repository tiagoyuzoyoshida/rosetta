use std::collections::BTreeSet;
use std::iter::Peekable;
use std::vec::IntoIter;

use super::model::{
    inline, link_targets, slug, Area, Inline, Kind, Problem, Procedure, Step, System,
};

const LABELS: [&str; 10] = [
    "Always",
    "Why",
    "Flow",
    "Owns",
    "Must hold",
    "Fails when",
    "Effects",
    "Takes",
    "Gives",
    "Entry",
];

const EXPECTED_TITLE: &str = "expected \"# <name>\" first";
const ONE_TITLE: &str = "only one \"# \" title per file";
const NO_NAME: &str = "heading has no name";
const HEADING_TOO_DEEP: &str = "only \"# \" and \"## \" headings are allowed";
const SYSTEM_NO_PROCEDURES: &str = "system.md holds no pages";
const NEEDS_PARAGRAPH: &str = "needs at least one paragraph";
const STEPS_BELONG_TO_PROCEDURES: &str = "steps belong to entry points and operations";
const PARTS_BELONG_TO_DATA: &str = "parts belong to data; write steps, or move it to data/";
const STEPS_NOT_IN_DATA: &str = "data sections cannot have steps";
const PART_MUST_BE_DATA_LINK: &str = "a part must be exactly one link to data/<slug>";
const NEEDS_SUMMARY: &str = "section needs a one-sentence summary";
const ONE_SUMMARY_PARAGRAPH: &str = "a section's summary is one paragraph";
const PROSE_AFTER_BODY: &str = "prose after steps or parts";
const FIRST_ITEM_INDENTED: &str = "first step or part must not be indented";
const NO_SLUG: &str = "section name has no letters or digits";
const UNCLOSED_BACKTICK: &str = "unclosed backtick";
const LINKS_ONLY_IN_ITEMS: &str = "links are allowed only in summaries, steps, and parts";
const NESTED_NEEDS_COLON: &str = "a step with nested items must end with \":\"";
const COLON_NEEDS_NESTED: &str = "a step ending with \":\" needs nested items";

/// Reads `system.md` text. `file` is the repository-relative path used in problems.
/// Problems are sorted by line. The system is `None` when the text has no `# ` heading.
pub fn read_system(file: &str, source: &str) -> (Option<System>, Vec<Problem>) {
    let mut reader = Reader::new(file);
    let mut lines = classify_lines(source);
    let system = reader.read_title(&mut lines).map(|(title_line, name)| {
        let paragraphs = reader.read_node_text(&mut lines, NodeKind::System, title_line);
        System { name, paragraphs }
    });
    (system, reader.finish())
}

/// Reads one area file. `id` is the area ID. `Area::areas` is left empty.
/// Problems are sorted by line. The area is `None` when the text has no `# ` heading.
pub fn read_area(file: &str, id: &str, source: &str) -> (Option<Area>, Vec<Problem>) {
    let mut reader = Reader::new(file);
    let mut lines = classify_lines(source);
    let area = reader.read_title(&mut lines).map(|(title_line, name)| {
        let paragraphs = reader.read_node_text(&mut lines, NodeKind::Area, title_line);
        let procedures = reader.read_procedures(&mut lines, id);
        Area {
            id: id.to_string(),
            name,
            file: file.to_string(),
            paragraphs,
            procedures,
            areas: Vec::new(),
        }
    });
    (area, reader.finish())
}

/// Reads one data file under `.rosetta/data/`.
/// Problems are sorted by line. Returns no procedures when the text has no `# ` heading.
pub fn read_data(file: &str, source: &str) -> (Vec<Procedure>, Vec<Problem>) {
    let mut reader = Reader::new(file);
    let mut lines = classify_lines(source);
    let Some(_) = reader.read_title(&mut lines) else {
        return (Vec::new(), reader.finish());
    };
    reader.skip_data_preamble(&mut lines);
    let data = reader.read_data_sections(&mut lines);
    (data, reader.finish())
}

#[derive(Clone, Copy)]
enum Class<'a> {
    Blank,
    Title(&'a str),
    ProcedureHeading(&'a str),
    HeadingTooDeep,
    Step { indent: usize, text: &'a str },
    Part { indent: usize, text: &'a str },
    Label(&'static str),
    Prose(&'a str),
}

type Lines<'a> = Peekable<IntoIter<(usize, Class<'a>)>>;

fn classify_lines(source: &str) -> Lines<'_> {
    let classified: Vec<(usize, Class)> = source
        .lines()
        .enumerate()
        .map(|(index, line)| (index + 1, classify(line.strip_suffix('\r').unwrap_or(line))))
        .collect();
    classified.into_iter().peekable()
}

fn classify(line: &str) -> Class<'_> {
    if line.trim().is_empty() {
        return Class::Blank;
    }
    if let Some(name) = line.strip_prefix("# ") {
        return Class::Title(name.trim());
    }
    if let Some(name) = line.strip_prefix("## ") {
        return Class::ProcedureHeading(name.trim());
    }
    if line.starts_with('#') {
        return Class::HeadingTooDeep;
    }
    if let Some((indent, text)) = step_parts(line) {
        return Class::Step { indent, text };
    }
    if let Some((indent, text)) = bullet_parts(line) {
        return Class::Part { indent, text };
    }
    if let Some(name) = label_name(line) {
        return Class::Label(name);
    }
    Class::Prose(line.trim())
}

fn step_parts(line: &str) -> Option<(usize, &str)> {
    let numbered = line.trim_start_matches(' ');
    let indent = line.len() - numbered.len();
    let after_digits = numbered.trim_start_matches(|character: char| character.is_ascii_digit());
    if after_digits.len() == numbered.len() {
        return None;
    }
    Some((indent, after_digits.strip_prefix(". ")?.trim()))
}

fn bullet_parts(line: &str) -> Option<(usize, &str)> {
    let bulleted = line.trim_start_matches(' ');
    let indent = line.len() - bulleted.len();
    Some((indent, bulleted.strip_prefix("- ")?.trim()))
}

fn label_name(line: &str) -> Option<&'static str> {
    LABELS.into_iter().find(|&name| {
        line.strip_prefix(name)
            .is_some_and(|rest| rest.starts_with(": "))
    })
}

fn label_message(name: &str) -> String {
    format!("\"{name}\" was removed in format 5; state the fact in the summary and leave out the reason")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NodeKind {
    System,
    Area,
}

#[derive(Default)]
struct Paragraphs {
    closed: Vec<String>,
    open: Option<String>,
}

impl Paragraphs {
    fn push_line(&mut self, text: &str) {
        match &mut self.open {
            Some(paragraph) => {
                paragraph.push(' ');
                paragraph.push_str(text);
            }
            None => self.open = Some(text.to_string()),
        }
    }

    fn close(&mut self) {
        if let Some(paragraph) = self.open.take() {
            self.closed.push(paragraph);
        }
    }
}

struct Reader<'a> {
    file: &'a str,
    problems: Vec<Problem>,
}

impl<'a> Reader<'a> {
    fn new(file: &'a str) -> Self {
        Reader {
            file,
            problems: Vec::new(),
        }
    }

    fn report(&mut self, line: usize, message: &str) {
        self.problems.push(Problem {
            file: self.file.to_string(),
            line,
            message: message.to_string(),
        });
    }

    fn check_backticks(&mut self, line: usize, text: &str) {
        if text.matches('`').count() % 2 == 1 {
            self.report(line, UNCLOSED_BACKTICK);
        }
    }

    /// Checks a line outside summaries, steps, and parts: backticks, and no links.
    fn check_text(&mut self, line: usize, text: &str) {
        self.check_backticks(line, text);
        if !link_targets(text).is_empty() {
            self.report(line, LINKS_ONLY_IN_ITEMS);
        }
    }

    fn finish(mut self) -> Vec<Problem> {
        self.problems.sort_by_key(|problem| problem.line);
        self.problems
    }

    /// Consumes lines up to and including the title. Only the first line before
    /// the title is reported.
    fn read_title(&mut self, lines: &mut Lines) -> Option<(usize, String)> {
        let mut reported = false;
        for (number, class) in lines.by_ref() {
            match class {
                Class::Blank => {}
                Class::Title(name) => {
                    if name.is_empty() {
                        self.report(number, NO_NAME);
                    }
                    return Some((number, name.to_string()));
                }
                _ if !reported => {
                    self.report(number, EXPECTED_TITLE);
                    reported = true;
                }
                _ => {}
            }
        }
        if !reported {
            self.report(0, EXPECTED_TITLE);
        }
        None
    }

    /// Reads the title's paragraphs. For an area it stops before
    /// the first `## ` heading; for the system it skips every `## ` section.
    fn read_node_text(
        &mut self,
        lines: &mut Lines,
        kind: NodeKind,
        title_line: usize,
    ) -> Vec<String> {
        let mut paragraphs = Paragraphs::default();
        while let Some(&(number, class)) = lines.peek() {
            if kind == NodeKind::Area && matches!(class, Class::ProcedureHeading(_)) {
                break;
            }
            lines.next();
            match class {
                Class::Blank => paragraphs.close(),
                Class::Title(_) => self.report(number, ONE_TITLE),
                Class::ProcedureHeading(_) => {
                    self.report(number, SYSTEM_NO_PROCEDURES);
                    while lines
                        .next_if(|(_, class)| !matches!(class, Class::ProcedureHeading(_)))
                        .is_some()
                    {}
                }
                Class::HeadingTooDeep => self.report(number, HEADING_TOO_DEEP),
                Class::Step { .. } => self.report(number, STEPS_BELONG_TO_PROCEDURES),
                Class::Part { .. } => self.report(number, PARTS_BELONG_TO_DATA),
                Class::Label(name) => self.report(number, &label_message(name)),
                Class::Prose(text) => {
                    self.check_text(number, text);
                    paragraphs.push_line(text);
                }
            }
        }
        paragraphs.close();
        if paragraphs.closed.is_empty() {
            self.report(title_line, NEEDS_PARAGRAPH);
        }
        paragraphs.closed
    }

    fn skip_data_preamble(&mut self, lines: &mut Lines) {
        while let Some(&(number, class)) = lines.peek() {
            if matches!(class, Class::ProcedureHeading(_)) {
                break;
            }
            lines.next();
            match class {
                Class::Blank | Class::Prose(_) => {}
                Class::Title(_) => self.report(number, ONE_TITLE),
                Class::ProcedureHeading(_) => {}
                Class::HeadingTooDeep => self.report(number, HEADING_TOO_DEEP),
                Class::Step { .. } => self.report(number, STEPS_BELONG_TO_PROCEDURES),
                Class::Part { .. } => self.report(number, PARTS_BELONG_TO_DATA),
                Class::Label(name) => self.report(number, &label_message(name)),
            }
        }
    }

    fn read_procedures(&mut self, lines: &mut Lines, area_id: &str) -> Vec<Procedure> {
        self.read_sections(lines, Some(area_id))
    }

    fn read_data_sections(&mut self, lines: &mut Lines) -> Vec<Procedure> {
        self.read_sections(lines, None)
    }

    fn read_sections(&mut self, lines: &mut Lines, area_id: Option<&str>) -> Vec<Procedure> {
        let mut procedures = Vec::new();
        let mut seen_ids = BTreeSet::new();
        while let Some((number, Class::ProcedureHeading(name))) = lines.next() {
            let id = match area_id {
                Some(prefix) => format!("{prefix}/{}", slug(name)),
                None => format!("data/{}", slug(name)),
            };
            if name.is_empty() {
                self.report(number, NO_NAME);
            } else if slug(name).is_empty() {
                self.report(number, NO_SLUG);
            } else if area_id.is_some() && !seen_ids.insert(id.clone()) {
                self.report(number, &format!("duplicate section \"{id}\""));
            }
            procedures.push(self.read_section(lines, id, name, number, area_id.is_none()));
        }
        procedures
    }

    fn read_section(
        &mut self,
        lines: &mut Lines,
        id: String,
        name: &str,
        heading_line: usize,
        is_data: bool,
    ) -> Procedure {
        let mut state = ProcedureState::default();
        while let Some((number, class)) =
            lines.next_if(|(_, class)| !matches!(class, Class::ProcedureHeading(_)))
        {
            self.read_section_line(&mut state, number, class, is_data);
        }
        state.summary.close();
        let steps = state.steps.finish();
        let summary = state.summary.closed.into_iter().next().unwrap_or_default();
        if summary.is_empty() {
            self.report(heading_line, NEEDS_SUMMARY);
        }
        let kind = if is_data {
            Kind::Data
        } else if summary.starts_with("When ") {
            Kind::Entry
        } else {
            Kind::Operation
        };
        self.check_shape(&steps);
        Procedure {
            id,
            name: name.to_string(),
            file: self.file.to_string(),
            line: heading_line,
            summary,
            steps,
            kind,
        }
    }

    fn check_shape(&mut self, items: &[Step]) {
        for item in items {
            let trimmed = item.text.trim();
            if !item.steps.is_empty() && !trimmed.ends_with(':') {
                self.report(item.line, NESTED_NEEDS_COLON);
            } else if item.steps.is_empty() && trimmed.ends_with(':') {
                self.report(item.line, COLON_NEEDS_NESTED);
            }
            self.check_shape(&item.steps);
        }
    }

    fn read_section_line(
        &mut self,
        state: &mut ProcedureState,
        number: usize,
        class: Class,
        is_data: bool,
    ) {
        match class {
            Class::Blank => {
                state.summary.close();
                state.in_extra_paragraph = false;
            }
            Class::Title(_) => self.report(number, ONE_TITLE),
            Class::ProcedureHeading(_) => {}
            Class::HeadingTooDeep => self.report(number, HEADING_TOO_DEEP),
            Class::Step { indent, text } => {
                if is_data {
                    self.report(number, STEPS_NOT_IN_DATA);
                    return;
                }
                self.push_body_item(state, indent, text, number, false);
            }
            Class::Part { indent, text } => {
                if !is_data {
                    self.report(number, PARTS_BELONG_TO_DATA);
                    return;
                }
                self.push_body_item(state, indent, text, number, true);
            }
            Class::Label(name) => self.report(number, &label_message(name)),
            Class::Prose(_) if state.in_body => self.report(number, PROSE_AFTER_BODY),
            Class::Prose(_) if !state.summary.closed.is_empty() => {
                if !state.in_extra_paragraph {
                    self.report(number, ONE_SUMMARY_PARAGRAPH);
                    state.in_extra_paragraph = true;
                }
            }
            Class::Prose(text) => {
                self.check_backticks(number, text);
                state.summary.push_line(text);
            }
        }
    }

    fn push_body_item(
        &mut self,
        state: &mut ProcedureState,
        indent: usize,
        text: &str,
        number: usize,
        is_part: bool,
    ) {
        state.summary.close();
        state.in_body = true;
        if state.steps.is_empty() && indent > 0 {
            self.report(number, FIRST_ITEM_INDENTED);
        }
        self.check_backticks(number, text);
        if is_part && !is_single_data_link(text) {
            self.report(number, PART_MUST_BE_DATA_LINK);
        }
        state.steps.push(indent, text, number);
    }
}

fn is_single_data_link(text: &str) -> bool {
    let runs = inline(text);
    matches!(
        runs.as_slice(),
        [Inline::Link { target, .. }]
            if target.strip_prefix("data/").is_some_and(|s| !s.is_empty() && !s.contains('/'))
    )
}

#[derive(Default)]
struct ProcedureState {
    in_body: bool,
    summary: Paragraphs,
    in_extra_paragraph: bool,
    steps: StepTree,
}

/// Builds nested steps from a flat sequence of indented steps.
#[derive(Default)]
struct StepTree {
    done: Vec<Step>,
    open: Vec<(usize, Step)>,
}

impl StepTree {
    fn is_empty(&self) -> bool {
        self.done.is_empty() && self.open.is_empty()
    }

    /// A deeper indent opens a child. Otherwise the levels deeper than `indent`
    /// close, and the step becomes a sibling of the level at or just above it.
    fn push(&mut self, indent: usize, text: &str, line: usize) {
        let is_child = self.open.last().is_some_and(|&(open, _)| indent > open);
        if !is_child {
            while self.open.last().is_some_and(|&(open, _)| open > indent) {
                self.close_last();
            }
            self.close_last();
        }
        self.open.push((
            indent,
            Step {
                text: text.to_string(),
                line,
                links: link_targets(text),
                steps: Vec::new(),
            },
        ));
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

    fn finish(&mut self) -> Vec<Step> {
        while !self.open.is_empty() {
            self.close_last();
        }
        std::mem::take(&mut self.done)
    }
}
