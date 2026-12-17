use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use crate::anchor::Status;
use crate::map::{inline, Graph, Inline};
use crate::review::Word;

use super::app::MapState;
use super::review::Review;
use super::review_draw::render_corrected_words;
use super::style::{
    color, status_mark, status_role, status_words, Role, Theme, BG_TAG, BG_TAG_DATA,
    REVIEW_CHANGED_BG,
};
use super::view::{Item, ItemKind, Link, NavKind, Target, View};

const PENDING_BANNER: &str = "Not finished: not yet tied to the code.";
const STALE_BANNER: &str =
    "Out of date: the code changed since this text was written. Press u to copy the prompt for your agent.";
const BROKEN_BANNER: &str =
    "Broken: the code this describes is gone or not anchored. Press u to copy the prompt for your agent.";
const STALE_INSIDE_BANNER: &str =
    "Something inside is out of date. Follow the marked items to find it.";
const BROKEN_INSIDE_BANNER: &str =
    "Something inside is broken. Follow the marked items to find it.";
pub const STEP_GUIDE: &str = "│   ";

/// The notes shown under the system screen's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Notes<'a> {
    pub unfinished: bool,
    pub problem_count: usize,
    pub unmapped: &'a [String],
}

fn link_style(theme: Theme) -> Style {
    theme.link_style(None, false)
}

/// Plain runs take `base`; terms in `Term`; link text in `Link`.
pub fn inline_spans_with(text: &str, theme: Theme, base: Style) -> Vec<Span<'static>> {
    inline_link_spans(text, &[], None, None, theme, base)
}

/// Plain runs take `base`; terms in `Term`; resolved links take their kind's color and
/// highlight state, followed by drift status marks when applicable.
pub fn inline_link_spans(
    text: &str,
    links: &[Link],
    highlighted: Option<usize>,
    review: Option<&Review>,
    theme: Theme,
    base: Style,
) -> Vec<Span<'static>> {
    build_inline_spans(text, links, highlighted, review, theme, base, false)
}

fn build_inline_spans(
    text: &str,
    links: &[Link],
    highlighted: Option<usize>,
    review: Option<&Review>,
    theme: Theme,
    base: Style,
    control: bool,
) -> Vec<Span<'static>> {
    let mut link_idx = 0usize;
    let mut spans = Vec::new();
    for run in inline(text) {
        match run {
            Inline::Plain(plain) => spans.push(Span::styled(plain, base)),
            Inline::Link { text, target } => {
                if let Some(link) = links
                    .get(link_idx)
                    .filter(|l| l.target == Target::Procedure(target.clone()))
                {
                    let is_hl = highlighted == Some(link_idx);
                    let mut style = theme.link_style(link.kind, is_hl);
                    if control && !is_hl {
                        style = style.add_modifier(Modifier::BOLD);
                    }
                    if theme.color && !is_hl && review.is_some_and(|r| r.marks_link(&target)) {
                        style = style.bg(REVIEW_CHANGED_BG);
                    }
                    spans.push(Span::styled(text, style));
                    if let Some(status) = link.status.filter(|s| *s != Status::Fresh) {
                        spans.push(Span::styled(
                            format!(" {}", status_mark(status)),
                            theme.style(status_role(status)),
                        ));
                    }
                    link_idx += 1;
                } else {
                    let mut style = link_style(theme);
                    if control {
                        style = style.add_modifier(Modifier::BOLD);
                    }
                    spans.push(Span::styled(text, style));
                }
            }
            Inline::Term(term) => {
                let term_style = if control {
                    theme.style(Role::Keyword)
                } else {
                    theme.style(Role::Term)
                };
                let label = if theme.color {
                    term
                } else {
                    format!("`{term}`")
                };
                spans.push(Span::styled(label, term_style));
            }
        }
    }
    spans
}

/// Plain runs unstyled; terms in the `Term` style (italic, with backticks kept when there is no
/// color); link text in the `Link` style (soft rose underlined, underlined without color).
pub fn inline_spans(text: &str, theme: Theme) -> Vec<Span<'static>> {
    inline_spans_with(text, theme, Style::default())
}

pub fn kind_tag_span(label: &str, theme: Theme) -> Span<'static> {
    if theme.color {
        let (role, bg) = if label == "data" {
            (Role::Data, BG_TAG_DATA)
        } else {
            (Role::Link, BG_TAG)
        };
        Span::styled(
            format!(" {label} "),
            Style::default()
                .fg(color(role).expect("tag role has color"))
                .bg(bg),
        )
    } else {
        Span::raw(format!("[{label}]"))
    }
}

pub fn wrap_spans(spans: Vec<Span<'static>>, hang: usize, width: usize) -> Vec<Line<'static>> {
    wrap(spans, hang, width)
}

/// Text with link targets and term backticks removed, keeping link text and terms.
pub fn strip_markup(text: &str) -> String {
    inline(text)
        .into_iter()
        .map(|run| match run {
            Inline::Plain(plain) => plain,
            Inline::Link { text, .. } => text,
            Inline::Term(term) => term,
        })
        .collect()
}

/// The banner of a node. `own` is the status of the node's own anchors, `None` for the
/// system and areas. A node whose own anchors are fresh but whose `rolled_up` status is
/// not says only that the drift is inside it.
pub fn banner(own: Option<Status>, rolled_up: Status, theme: Theme) -> Vec<Line<'static>> {
    if matches!(own, Some(Status::Pending)) {
        return vec![Line::from(Span::styled(
            format!("{} {PENDING_BANNER}", status_mark(Status::Pending)),
            theme.style(status_role(Status::Pending)),
        ))];
    }
    let (status, words) = match (own, rolled_up) {
        (_, Status::Fresh | Status::Pending) => return Vec::new(),
        (Some(Status::Stale), _) => (Status::Stale, STALE_BANNER),
        (Some(Status::Broken), _) => (Status::Broken, BROKEN_BANNER),
        (_, Status::Stale) => (Status::Stale, STALE_INSIDE_BANNER),
        (_, Status::Broken) => (Status::Broken, BROKEN_INSIDE_BANNER),
    };
    let style = theme
        .style(status_role(status))
        .add_modifier(Modifier::BOLD);
    vec![Line::from(Span::styled(
        format!("{} {words}", status_mark(status)),
        style,
    ))]
}

/// The paragraphs as lines, one blank line between them.
pub fn prose_lines<S: AsRef<str>>(paragraphs: &[S], theme: Theme) -> Vec<Line<'static>> {
    prose_lines_with(paragraphs, theme, Style::default())
}

pub fn prose_lines_with<S: AsRef<str>>(
    paragraphs: &[S],
    theme: Theme,
    base: Style,
) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    for text in paragraphs {
        if !lines.is_empty() {
            lines.push(Line::default());
        }
        lines.push(Line::from(inline_spans_with(text.as_ref(), theme, base)));
    }
    lines
}

pub fn system_map_line(view: &View, state: MapState, theme: Theme) -> Line<'static> {
    match state {
        MapState::Matches => Line::from(Span::styled(
            "● map matches the code",
            theme.style(Role::Fresh),
        )),
        MapState::Writing => Line::from(Span::styled(
            "● the map is being written",
            theme.style(Role::Dim),
        )),
        MapState::Unfinished => Line::from(Span::styled(
            "● the map is not finished",
            theme.style(Role::Dim),
        )),
        MapState::Problems(1) => Line::from(Span::raw("● 1 problem in the map")),
        MapState::Problems(n) => Line::from(Span::raw(format!("● {n} problems in the map"))),
        MapState::Drifted => {
            let (_, stale, broken) = view.summary();
            let worst = if broken > 0 {
                Role::Broken
            } else {
                Role::Stale
            };
            let mut parts = Vec::new();
            if stale > 0 {
                parts.push(format!("{stale} {}", status_words(Status::Stale)));
            }
            if broken > 0 {
                parts.push(format!("{broken} {}", status_words(Status::Broken)));
            }
            Line::from(Span::styled(
                format!("● {}", parts.join(", ")),
                theme.style(worst),
            ))
        }
    }
}

pub fn first_sentence(text: &str) -> String {
    let plain = strip_markup(text);
    let trimmed = plain.trim();
    if let Some(idx) = trimmed.find(". ") {
        trimmed[..=idx].to_string()
    } else if let Some(idx) = trimmed.find(".\n") {
        trimmed[..=idx].to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn system_notes(notes: Notes<'_>) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    if notes.unfinished {
        lines.push(Line::raw(
            "The map is not finished. Press u to copy the prompt for your agent.",
        ));
    } else {
        match notes.problem_count {
            0 => {}
            1 => lines.push(Line::raw(
                "The map has 1 problem. Press u to copy the prompt for your agent.",
            )),
            count => lines.push(Line::raw(format!(
                "The map has {count} problems. Press u to copy the prompt for your agent."
            ))),
        }
    }
    if !notes.unmapped.is_empty() {
        lines.push(Line::raw(format!(
            "Not mapped yet: {}.",
            notes.unmapped.join(", ")
        )));
    }
    lines
}

pub struct Preview {
    pub title: Option<(String, Option<&'static str>)>,
    pub lines: Vec<Line<'static>>,
}

fn nav_spans(
    kind: NavKind,
    links: &[Link],
    highlighted: Option<usize>,
    review: Option<&Review>,
    theme: Theme,
) -> (Vec<Span<'static>>, usize) {
    let dim = theme.style(Role::Dim);
    let faint = theme.style(Role::Faint);
    let label = match kind {
        NavKind::Parts => "Parts       ",
        NavKind::PartOf => "Part of     ",
        NavKind::AppearsIn => "Appears in  ",
    };
    let mut spans = vec![Span::styled(label, dim)];
    for (i, link) in links.iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled(" · ", faint));
        }
        let is_hl = highlighted == Some(i);
        let mut style = theme.link_style(link.kind, is_hl);
        if theme.color && !is_hl {
            if let Target::Procedure(id) = &link.target {
                if review.is_some_and(|r| r.marks_link(id)) {
                    style = style.bg(REVIEW_CHANGED_BG);
                }
            }
        }
        spans.push(Span::styled(link.text.clone(), style));
        if let Some(status) = link.status.filter(|s| *s != Status::Fresh) {
            spans.push(Span::styled(
                format!(" {}", status_mark(status)),
                theme.style(status_role(status)),
            ));
        }
    }
    (spans, label.chars().count())
}

pub struct TargetPreview {
    pub name: String,
    pub label: Option<&'static str>,
    pub groups: Vec<Vec<Line<'static>>>,
}

/// Preview groups (banner, prose, body) and title for `target`.
pub fn preview_target(
    view: &View,
    target: &Target,
    theme: Theme,
    width: usize,
) -> Option<TargetPreview> {
    let node = view.node(target)?;
    let dim = theme.style(Role::Dim);
    let faint = theme.style(Role::Faint);
    let items = if matches!(target, Target::Procedure(_)) {
        view.items(target, false)
    } else {
        Vec::new()
    };
    let summary_links: &[Link] = items
        .iter()
        .find(|entry| matches!(entry.kind, ItemKind::Summary { .. }))
        .map(|entry| entry.links.as_slice())
        .unwrap_or(&[]);
    let mut steps = Vec::new();
    let mut nav = Vec::new();
    for entry in &items {
        match &entry.kind {
            ItemKind::Step { number, text } => {
                let (spans, cont) =
                    step_line(number, text, &entry.links, None, None, theme, faint, dim);
                steps.extend(wrap_with_cont(spans, &cont, width));
            }
            ItemKind::Nav { kind } => {
                let (spans, hang) = nav_spans(*kind, &entry.links, None, None, theme);
                nav.extend(wrap(spans, hang, width));
            }
            ItemKind::Child(_) | ItemKind::Summary { .. } => {}
        }
    }
    let node_banner = banner(view.own_status(target), view.status(target), theme);
    let wrapped_banner: Vec<Line<'static>> = node_banner
        .into_iter()
        .flat_map(|line| wrap(line.spans, 0, width))
        .collect();
    let mut prose = Vec::new();
    for (idx, text) in node.paragraphs.iter().enumerate() {
        if idx > 0 {
            prose.push(Line::default());
        }
        let links = if idx == 0 { summary_links } else { &[] };
        prose.push(Line::from(inline_link_spans(
            text.as_ref(),
            links,
            None,
            None,
            theme,
            dim,
        )));
    }
    let wrapped_prose: Vec<Line<'static>> = prose
        .into_iter()
        .flat_map(|line| {
            if line.spans.is_empty() {
                vec![line]
            } else {
                wrap(line.spans, 0, width)
            }
        })
        .collect();
    Some(TargetPreview {
        name: node.name.into_owned(),
        label: view.kind_label(target),
        groups: vec![wrapped_banner, wrapped_prose, steps, nav],
    })
}

/// Preview content for the selected item's highlighted link, or `None` when it does not open.
pub fn preview_content(
    view: &View,
    item: Option<&Item>,
    highlighted_link: usize,
    theme: Theme,
    width: usize,
) -> Option<Preview> {
    let item = item?;
    let target = item.opens(highlighted_link)?;
    let preview = preview_target(view, target, theme, width)?;
    let title = Some((preview.name, preview.label));

    let mut lines = Vec::new();
    for group in preview.groups.into_iter().filter(|group| !group.is_empty()) {
        if !lines.is_empty() {
            lines.push(Line::default());
        }
        lines.extend(group);
    }
    Some(Preview { title, lines })
}

/// The lines of an item wrapped to `width` cells, with the cursor style on every line.
/// `name` is the name of a child item.
pub fn item_lines(
    item: &Item,
    name: &str,
    selected: bool,
    highlighted_link: Option<usize>,
    review: Option<&Review>,
    theme: Theme,
    width: usize,
) -> Vec<Line<'static>> {
    let (line, cont_prefix) = item_line(item, name, selected, highlighted_link, review, theme);
    let mut lines = wrap_with_cont(line.spans, &cont_prefix, width);
    if selected {
        apply_cursor_style(&mut lines, theme, width);
    }
    lines
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn corrected_summary_lines(
    words: &[Word],
    links: &[Link],
    selected: bool,
    highlighted_link: Option<usize>,
    now_graph: &Graph<'_>,
    before_graph: Option<&Graph<'_>>,
    review: Option<&Review>,
    theme: Theme,
    width: usize,
) -> Vec<Line<'static>> {
    let spans = render_corrected_words(
        words,
        links,
        highlighted_link,
        false,
        now_graph,
        before_graph,
        review,
        theme,
    );
    let mut lines = wrap_with_cont(spans, &[], width);
    if selected {
        apply_cursor_style(&mut lines, theme, width);
    }
    lines
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn corrected_step_item_lines(
    number: &str,
    control: bool,
    words: &[Word],
    links: &[Link],
    selected: bool,
    highlighted_link: Option<usize>,
    now_graph: &Graph<'_>,
    before_graph: Option<&Graph<'_>>,
    review: Option<&Review>,
    theme: Theme,
    width: usize,
) -> Vec<Line<'static>> {
    let (mut spans, mut cont) = gutter_prefix(selected, theme);
    let (prefix_spans, prefix_cont) = step_prefix(number, theme, theme.style(Role::Dim));
    spans.extend(prefix_spans);
    cont.extend(prefix_cont);
    spans.extend(render_corrected_words(
        words,
        links,
        highlighted_link,
        control,
        now_graph,
        before_graph,
        review,
        theme,
    ));
    let mut lines = wrap_with_cont(spans, &cont, width);
    if selected {
        apply_cursor_style(&mut lines, theme, width);
    }
    lines
}

pub(crate) fn removed_step_lines(
    depth: usize,
    pad_w: usize,
    words: &[Word],
    now_graph: &Graph<'_>,
    before_graph: Option<&Graph<'_>>,
    theme: Theme,
    width: usize,
) -> Vec<Line<'static>> {
    let faint = theme.style(Role::Faint);
    let (mut spans, mut cont) = gutter_prefix(false, theme);
    for _ in 0..depth {
        spans.push(Span::styled(STEP_GUIDE, faint));
        cont.push(('│', faint));
        cont.extend([(' ', Style::default()); 3]);
    }
    spans.push(Span::raw(" ".repeat(pad_w)));
    cont.extend(vec![(' ', Style::default()); pad_w]);
    spans.extend(render_corrected_words(
        words,
        &[],
        None,
        false,
        now_graph,
        before_graph,
        None,
        theme,
    ));
    wrap_with_cont(spans, &cont, width)
}

fn apply_cursor_style(lines: &mut [Line<'static>], theme: Theme, width: usize) {
    let sel = theme.cursor_style();
    for line in lines {
        let line_w = line.width();
        if line_w < width {
            line.spans.push(Span::raw(" ".repeat(width - line_w)));
        }
        for span in &mut line.spans {
            if theme.color {
                if span.style.bg.is_none() {
                    span.style.bg = sel.bg;
                }
            } else {
                span.style = span.style.patch(sel);
            }
        }
    }
}

fn gutter_prefix(selected: bool, theme: Theme) -> (Vec<Span<'static>>, Vec<(char, Style)>) {
    let rose = theme.style(Role::Rose);
    let col0 = if selected {
        Span::styled("▌", rose)
    } else {
        Span::raw(" ")
    };
    let spans = vec![col0, Span::raw(" ")];
    let cont = vec![
        if selected {
            ('▌', rose)
        } else {
            (' ', Style::default())
        },
        (' ', Style::default()),
    ];
    (spans, cont)
}

/// The unwrapped line of an item, and the continuation prefix cells for wrapped lines.
fn item_line(
    item: &Item,
    name: &str,
    selected: bool,
    highlighted_link: Option<usize>,
    review: Option<&Review>,
    theme: Theme,
) -> (Line<'static>, Vec<(char, Style)>) {
    let dim = theme.style(Role::Dim);
    let (mut spans, mut cont) = gutter_prefix(selected, theme);

    let single_status = item.links.first().and_then(|l| l.status);
    match &item.kind {
        ItemKind::Child(Target::Area(_)) => {
            let bold = Style::default().add_modifier(Modifier::BOLD);
            spans.push(Span::styled(name.to_string(), bold));
            if let Some(status) = single_status.filter(|status| *status != Status::Fresh) {
                spans.push(Span::styled(
                    format!(" {}", status_mark(status)),
                    theme.style(status_role(status)),
                ));
            }
            return (Line::from(spans), cont);
        }
        ItemKind::Child(_) => {
            spans.push(Span::raw(name.to_string()));
        }
        ItemKind::Summary { text } => {
            let summary = inline_link_spans(
                text,
                &item.links,
                highlighted_link,
                review,
                theme,
                Style::default(),
            );
            return (Line::from(summary), Vec::new());
        }
        ItemKind::Step { number, text } => {
            let (step_spans, step_cont) = step_line(
                number,
                text,
                &item.links,
                highlighted_link,
                review,
                theme,
                dim,
                Style::default(),
            );
            spans.extend(step_spans);
            cont.extend(step_cont);
            return (Line::from(spans), cont);
        }
        ItemKind::Nav { kind } => {
            let (nav, hang) = nav_spans(*kind, &item.links, highlighted_link, review, theme);
            cont.extend(vec![(' ', Style::default()); hang]);
            spans.extend(nav);
            return (Line::from(spans), cont);
        }
    }
    if let Some(status) = single_status.filter(|status| *status != Status::Fresh) {
        spans.push(Span::styled(
            format!(" {}", status_mark(status)),
            theme.style(status_role(status)),
        ));
    }
    (Line::from(spans), cont)
}

fn step_prefix(
    number: &str,
    theme: Theme,
    num_style: Style,
) -> (Vec<Span<'static>>, Vec<(char, Style)>) {
    let faint = theme.style(Role::Faint);
    let depth = number.matches('.').count();
    let mut spans = Vec::new();
    let mut cont = Vec::new();
    for _ in 0..depth {
        spans.push(Span::styled(STEP_GUIDE, faint));
        cont.push(('│', faint));
        cont.extend([(' ', Style::default()); 3]);
    }
    let local = number.rsplit('.').next().unwrap_or(number);
    let num_prefix = format!("{local}. ");
    cont.extend(vec![(' ', Style::default()); num_prefix.chars().count()]);
    spans.push(Span::styled(num_prefix, num_style));
    (spans, cont)
}

#[allow(clippy::too_many_arguments)]
fn step_line(
    number: &str,
    text: &str,
    links: &[Link],
    highlighted_link: Option<usize>,
    review: Option<&Review>,
    theme: Theme,
    num_style: Style,
    base_style: Style,
) -> (Vec<Span<'static>>, Vec<(char, Style)>) {
    let (mut spans, cont) = step_prefix(number, theme, num_style);
    spans.extend(step_spans_with(
        text,
        links,
        highlighted_link,
        review,
        theme,
        base_style,
    ));
    (spans, cont)
}

/// Wraps styled text to `width` cells on spaces, indenting continuation lines by `hang`
/// cells. The first `hang` cells are a prefix that never breaks. A word wider than the
/// room left is cut hard. Styles follow their characters.
fn wrap(spans: Vec<Span<'static>>, hang: usize, width: usize) -> Vec<Line<'static>> {
    wrap_with_cont(spans, &vec![(' ', Style::default()); hang], width)
}

pub fn wrap_with_cont(
    spans: Vec<Span<'static>>,
    cont: &[(char, Style)],
    width: usize,
) -> Vec<Line<'static>> {
    let hang = cont.len();
    let cells: Vec<(char, Style)> = spans
        .iter()
        .flat_map(|span| span.content.chars().map(|c| (c, span.style)))
        .collect();
    let (prefix, rest) = cells.split_at(hang.min(cells.len()));
    let room = width.saturating_sub(hang).max(1);
    let mut rows: Vec<Vec<(char, Style)>> = vec![prefix.to_vec()];
    let mut used = 0;
    for word in rest.split(|(c, _)| *c == ' ') {
        if word.is_empty() {
            if used > 0 && used < room {
                rows.last_mut()
                    .expect("rows is never empty")
                    .push((' ', Style::default()));
                used += 1;
            }
            continue;
        }
        for chunk in word.chunks(room) {
            if used > 0 && used + 1 + chunk.len() > room {
                rows.push(cont.to_vec());
                used = 0;
            }
            let row = rows.last_mut().expect("rows is never empty");
            if used > 0 {
                let before = row.last().map_or(Style::default(), |cell| cell.1);
                let gap = if before == chunk[0].1 {
                    before
                } else {
                    Style::default()
                };
                row.push((' ', gap));
                used += 1;
            }
            row.extend_from_slice(chunk);
            used += chunk.len();
        }
    }
    rows.into_iter()
        .map(|row| Line::from(spans_of(&row)))
        .collect()
}

fn spans_of(cells: &[(char, Style)]) -> Vec<Span<'static>> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut text = String::new();
    let mut current: Option<Style> = None;
    for &(character, style) in cells {
        if current.is_some_and(|open| open != style) {
            spans.push(Span::styled(std::mem::take(&mut text), current.unwrap()));
        }
        current = Some(style);
        text.push(character);
    }
    if let Some(style) = current {
        spans.push(Span::styled(text, style));
    }
    spans
}

/// A step whose trimmed text ends with `:` is drawn as a control phrase; others use `base`.
fn step_spans_with(
    text: &str,
    links: &[Link],
    highlighted: Option<usize>,
    review: Option<&Review>,
    theme: Theme,
    base: Style,
) -> Vec<Span<'static>> {
    if text.trim().ends_with(':') {
        return build_inline_spans(
            text,
            links,
            highlighted,
            review,
            theme,
            theme.style(Role::Keyword),
            true,
        );
    }
    inline_link_spans(text, links, highlighted, review, theme, base)
}
