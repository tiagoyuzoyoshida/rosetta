use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Padding, Paragraph, Wrap};
use ratatui::Frame;

use crate::anchor::Status;
use crate::map::{Area, Graph, Kind};
use crate::review::{correct, Change, Corrected, CorrectedStep, Mark};

use super::app::{
    area_has_page, subtree_has_page, system_area_links, App, Frame as AppFrame, MapState, Mode,
};
use super::finder::Finder;
use super::review::{Progress, Review};
use super::review_draw::{change_tag_span, kind_label, render_corrected_words};
use super::rose::{rose_lines, ROSE, ROSE_WIDTH};
use super::style::{
    color, status_mark, status_role, status_words, Role, Theme, BG_BAR, REVIEW_ADDED_BG,
    REVIEW_CHANGED_BG, REVIEW_CHANGED_FG, REVIEW_REMOVED_BG,
};
use super::text::{
    banner, corrected_step_item_lines, corrected_summary_lines, first_sentence, item_lines,
    kind_tag_span, preview_content, preview_target, prose_lines, removed_step_lines,
    system_map_line, system_notes, wrap_spans, Notes,
};
use super::view::{Item, ItemKind, NavKind, Target};

const BREADCRUMB_SEP: &str = " › ";
const BADGE_TEXT: &str = " rosetta ";
const TRUNCATION_MARK: char = '…';
const MAIN_SHARE: u16 = 56;
const MAIN_MAX: u16 = 84;
const PREVIEW_MAX: u16 = 72;
const PREVIEW_GAP: u16 = 4;
const PREVIEW_REST_MARGIN: u16 = 10;
const PREVIEW_MIN_WIDTH: u16 = 100;
const DOC_TOP_PAD_SMALL: u16 = 1;
const DOC_TOP_PAD_LARGE: u16 = 3;
const DOC_TOP_PAD_MIN_HEIGHT: u16 = 30;
const LOGO_MIN_WIDTH: u16 = 80;
const LOGO_MIN_HEIGHT: u16 = 20;
const SYSTEM_COL_MAX: u16 = 64;
const SYSTEM_GAP: u16 = 4;
const ROSE_MARGIN: u16 = 2;
const GUTTER_WIDTH: u16 = 2;
const HELP_WIDTH: u16 = 62;
const HELP_HEIGHT: u16 = 23;
const NORMAL_REVIEW_KEY: &str = "r           review a change";
const IN_REVIEW_PAGE_KEY: &str = "p           show the change's own version of the page";
const KEYS: [&str; 12] = [
    "j / k       move the cursor between lines",
    "h / l       move between links on the line",
    "L           enter the highlighted link",
    "H           back the way you came",
    "J / K       scroll the document",
    "/           find anywhere, or . for here",
    NORMAL_REVIEW_KEY,
    "Esc         in a review, leave the review",
    "d           hide lines whose links are up to date",
    "u           copy the prompt for your agent",
    "?           this help",
    "q           quit",
];
const LEGEND_ROLE_START: usize = 3;
const LEGEND: [(Role, &str); 6] = [
    (Role::Fresh, "✓ up to date"),
    (Role::Stale, "~ out of date"),
    (Role::Broken, "✗ broken"),
    (Role::Keyword, "control"),
    (Role::Link, "operation"),
    (Role::Data, "data"),
];

pub fn draw(frame: &mut Frame, app: &App, theme: Theme) {
    let [body, bar] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(frame.area());
    if !matches!(app.mode(), Mode::Finder(_) | Mode::Picker(_)) {
        match app.target() {
            Target::System => draw_system(frame, body, app, theme),
            Target::Review => super::review_draw::draw_review(frame, body, app, theme),
            Target::Area(_) | Target::Procedure(_) | Target::Removed(_) => {
                draw_body(frame, body, app, theme);
            }
        }
    }
    draw_bottom_bar(frame, bar, app, theme);
    match app.mode() {
        Mode::Help(_) => draw_help(frame, app, theme),
        Mode::Finder(finder) => draw_finder(frame, body, app, finder, theme),
        Mode::Picker(picker) => super::review_draw::draw_picker(frame, body, picker, theme),
        Mode::Browse | Mode::Prompt(_) => {}
    }
}

struct Document {
    lines: Vec<Line<'static>>,
    first_item_line: Option<usize>,
    selected_range: Option<(usize, usize)>,
    selected_in_gutter: bool,
}

pub(crate) fn breadcrumb_line(app: &App, theme: Theme, width: usize) -> Line<'static> {
    let above: Vec<String> = if app.review().is_some() {
        let mut names = vec!["rosetta".to_string(), "Review".to_string()];
        let take_count = app.path().len().saturating_sub(2);
        names.extend(
            app.title()
                .into_iter()
                .skip(1)
                .take(take_count)
                .map(|s| s.replace('`', "")),
        );
        names
    } else {
        app.title()
            .into_iter()
            .take(app.path().len().saturating_sub(1))
            .map(|s| s.replace('`', ""))
            .collect()
    };
    if above.is_empty() || width == 0 {
        return Line::default();
    }
    let avail = width;
    let dim = theme.style(Role::Dim);
    let faint = theme.style(Role::Faint);
    let total_len: usize = above.iter().map(|s| s.chars().count()).sum::<usize>()
        + above.len().saturating_sub(1) * BREADCRUMB_SEP.chars().count();
    let mut spans = Vec::new();
    if total_len <= avail {
        for (i, name) in above.iter().enumerate() {
            if i > 0 {
                spans.push(Span::styled(BREADCRUMB_SEP, faint));
            }
            spans.push(Span::styled(name.clone(), dim));
        }
    } else {
        let joined = above.join(BREADCRUMB_SEP);
        spans.push(Span::styled(truncate_left(&joined, avail), dim));
    }
    Line::from(spans)
}

fn document_lines(app: &App, theme: Theme, pane_width: usize, text_width: usize) -> Document {
    let frame = app.frame();
    if let Target::Removed(id) = &frame.target {
        return removed_document_lines(app, id, theme, text_width);
    }
    let view = app.view();
    let node = view
        .node(&frame.target)
        .expect("every screen on the path exists");
    let status = view.status(&frame.target);
    let screen_banner = banner(view.own_status(&frame.target), status, theme);
    let review = app.review();
    let change = match &frame.target {
        Target::Procedure(id) => review.and_then(|r| r.change_of(id)),
        _ => None,
    };
    let corrected = match (&frame.target, change) {
        (Target::Procedure(id), Some(Change::Changed)) => {
            review.and_then(|r| r.corrected(id, &app.snapshot().map))
        }
        _ => None,
    };
    let before_graph = review.map(|r| Graph::new(r.before()));

    let mut lines = Vec::new();
    lines.push(breadcrumb_line(app, theme, text_width));
    lines.push(Line::default());

    let name_style = title_style(theme);
    let mut name_spans = vec![Span::styled(node.name.into_owned(), name_style)];
    if let Some(label) = view.kind_label(&frame.target) {
        name_spans.push(Span::raw("  "));
        name_spans.push(kind_tag_span(label, theme));
    }
    if let Some(change) = change {
        name_spans.push(Span::raw(" "));
        name_spans.push(change_tag_span(change, theme));
    }
    lines.extend(wrap_spans(name_spans, 0, text_width));

    let app_items = app.items();
    let has_summary_item = app_items
        .first()
        .is_some_and(|item| matches!(item.kind, ItemKind::Summary { .. }));
    let paragraphs = if has_summary_item {
        Vec::new()
    } else if let Some(corrected) = &corrected {
        if corrected.summary.is_empty() {
            Vec::new()
        } else {
            vec![Line::from(render_corrected_words(
                &corrected.summary,
                &[],
                None,
                false,
                view.graph(),
                before_graph.as_ref(),
                review,
                theme,
            ))]
        }
    } else {
        prose_lines(&node.paragraphs, theme)
    };
    let text_groups = [screen_banner, paragraphs];
    let mut text_block = Vec::new();
    for group in text_groups.into_iter().filter(|group| !group.is_empty()) {
        if !text_block.is_empty() {
            text_block.push(Line::default());
        }
        for line in group {
            text_block.extend(wrap_spans(line.spans, 0, text_width));
        }
    }
    if !text_block.is_empty() {
        lines.push(Line::default());
        lines.extend(text_block);
    }

    let mut first_item_line = None;
    let mut selected_range = None;
    let mut selected_in_gutter = false;
    let has_list_items = app_items
        .iter()
        .any(|item| !matches!(item.kind, ItemKind::Summary { .. }));
    if let Some(corrected) = &corrected.filter(|_| !app.drift_only()) {
        if !app_items.is_empty() || !corrected.steps.is_empty() {
            lines.push(Line::default());
            first_item_line = Some(lines.len());
            push_corrected_body(
                &app_items,
                corrected,
                frame,
                view.graph(),
                before_graph.as_ref(),
                review,
                theme,
                pane_width,
                &mut lines,
                &mut selected_range,
                &mut selected_in_gutter,
            );
        }
    } else if !app_items.is_empty() {
        lines.push(Line::default());
        first_item_line = Some(lines.len());
        let mut prev_was_step = false;
        let mut prev_was_summary = false;
        for (position, item) in app_items.into_iter().enumerate() {
            let after_summary = prev_was_summary && !matches!(item.kind, ItemKind::Summary { .. });
            let before_nav = prev_was_step
                && matches!(
                    item.kind,
                    ItemKind::Nav {
                        kind: NavKind::PartOf | NavKind::AppearsIn
                    }
                );
            if after_summary || before_nav {
                lines.push(Line::default());
            }
            let is_summary = matches!(item.kind, ItemKind::Summary { .. });
            prev_was_summary = is_summary;
            prev_was_step = matches!(item.kind, ItemKind::Step { .. });
            let name = match (&item.kind, item.opens(0)) {
                (ItemKind::Child(_), Some(target)) => view
                    .node(target)
                    .map_or(String::new(), |node| node.name.into_owned()),
                _ => String::new(),
            };
            let selected = position == frame.cursor;
            let highlighted_link = selected.then_some(frame.link);
            let start = lines.len();
            lines.extend(item_lines(
                &item,
                &name,
                selected,
                highlighted_link,
                review,
                theme,
                pane_width,
            ));
            let end = lines.len();
            if selected {
                selected_range = Some((start, end));
                selected_in_gutter = is_summary;
            }
        }
    }
    if app.drift_only() && !has_list_items {
        lines.push(Line::default());
        lines.extend(wrap_spans(
            vec![Span::styled(
                "Nothing here is out of date.",
                theme.style(Role::Dim),
            )],
            0,
            text_width,
        ));
    }

    Document {
        lines,
        first_item_line,
        selected_range,
        selected_in_gutter,
    }
}

fn title_style(theme: Theme) -> Style {
    if theme.color {
        Style::default()
            .fg(ratatui::style::Color::White)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().add_modifier(Modifier::BOLD)
    }
}

fn removed_document_lines(app: &App, id: &str, theme: Theme, text_width: usize) -> Document {
    let mut lines = Vec::new();
    lines.push(breadcrumb_line(app, theme, text_width));
    lines.push(Line::default());

    let Some(review) = app.review() else {
        return Document {
            lines,
            first_item_line: None,
            selected_range: None,
            selected_in_gutter: false,
        };
    };
    let before_graph = Graph::new(review.before());
    let Some(proc) = before_graph.procedure(id) else {
        return Document {
            lines,
            first_item_line: None,
            selected_range: None,
            selected_in_gutter: false,
        };
    };

    let title_spans = vec![
        Span::styled(proc.name.clone(), title_style(theme)),
        Span::raw("  "),
        kind_tag_span(kind_label(proc.kind), theme),
        Span::raw(" "),
        change_tag_span(Change::Removed, theme),
    ];
    lines.extend(wrap_spans(title_spans, 0, text_width));

    let now_graph = Graph::new(&app.snapshot().map);
    let corrected = correct(Some(proc), None);
    if !corrected.summary.is_empty() {
        lines.push(Line::default());
        let summary = render_corrected_words(
            &corrected.summary,
            &[],
            None,
            false,
            &now_graph,
            Some(&before_graph),
            None,
            theme,
        );
        lines.extend(wrap_spans(summary, 0, text_width));
    }
    if !corrected.steps.is_empty() {
        lines.push(Line::default());
        push_removed_steps(
            &corrected.steps,
            0,
            &now_graph,
            &before_graph,
            theme,
            text_width,
            &mut lines,
        );
    }

    Document {
        lines,
        first_item_line: None,
        selected_range: None,
        selected_in_gutter: false,
    }
}

fn push_removed_steps(
    steps: &[CorrectedStep],
    depth: usize,
    now_graph: &Graph<'_>,
    before_graph: &Graph<'_>,
    theme: Theme,
    width: usize,
    lines: &mut Vec<Line<'static>>,
) {
    for step in steps {
        lines.extend(removed_step_lines(
            depth,
            0,
            &step.words,
            now_graph,
            Some(before_graph),
            theme,
            width,
        ));
        push_removed_steps(
            &step.steps,
            depth + 1,
            now_graph,
            before_graph,
            theme,
            width,
            lines,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn push_corrected_body(
    app_items: &[Item],
    corrected: &Corrected,
    frame: &AppFrame,
    now_graph: &Graph<'_>,
    before_graph: Option<&Graph<'_>>,
    review: Option<&Review>,
    theme: Theme,
    pane_width: usize,
    lines: &mut Vec<Line<'static>>,
    selected_range: &mut Option<(usize, usize)>,
    selected_in_gutter: &mut bool,
) {
    let mut prev_was_summary = false;
    let mut has_steps = false;

    if let Some((position, item)) = app_items
        .iter()
        .enumerate()
        .find(|(_, item)| matches!(item.kind, ItemKind::Summary { .. }))
    {
        let selected = position == frame.cursor;
        let highlighted_link = selected.then_some(frame.link);
        let start = lines.len();
        lines.extend(corrected_summary_lines(
            &corrected.summary,
            &item.links,
            selected,
            highlighted_link,
            now_graph,
            before_graph,
            review,
            theme,
            pane_width,
        ));
        let end = lines.len();
        if selected {
            *selected_range = Some((start, end));
            *selected_in_gutter = true;
        }
        prev_was_summary = true;
    }

    let mut step_items = app_items
        .iter()
        .enumerate()
        .filter(|(_, item)| matches!(item.kind, ItemKind::Step { .. }));
    if !corrected.steps.is_empty() {
        if prev_was_summary {
            lines.push(Line::default());
        }
        emit_corrected_steps(
            &corrected.steps,
            0,
            &mut step_items,
            frame,
            now_graph,
            before_graph,
            review,
            theme,
            pane_width,
            lines,
            selected_range,
        );
        has_steps = true;
        prev_was_summary = false;
    }

    let mut prev_was_step = has_steps;
    for (position, item) in app_items.iter().enumerate() {
        let ItemKind::Nav { kind } = item.kind else {
            continue;
        };
        let before_nav = prev_was_step && matches!(kind, NavKind::PartOf | NavKind::AppearsIn);
        if prev_was_summary || before_nav {
            lines.push(Line::default());
        }
        prev_was_summary = false;
        prev_was_step = false;
        let selected = position == frame.cursor;
        let highlighted_link = selected.then_some(frame.link);
        let start = lines.len();
        lines.extend(item_lines(
            item,
            "",
            selected,
            highlighted_link,
            review,
            theme,
            pane_width,
        ));
        let end = lines.len();
        if selected {
            *selected_range = Some((start, end));
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_corrected_steps<'a>(
    steps: &[CorrectedStep],
    depth: usize,
    step_items: &mut impl Iterator<Item = (usize, &'a Item)>,
    frame: &AppFrame,
    now_graph: &Graph<'_>,
    before_graph: Option<&Graph<'_>>,
    review: Option<&Review>,
    theme: Theme,
    pane_width: usize,
    lines: &mut Vec<Line<'static>>,
    selected_range: &mut Option<(usize, usize)>,
) {
    let mut now_num = 0usize;
    for step in steps {
        if step.mark == Mark::Removed {
            let pad_w = format!("{}. ", now_num.max(1)).chars().count();
            lines.extend(removed_step_lines(
                depth,
                pad_w,
                &step.words,
                now_graph,
                before_graph,
                theme,
                pane_width,
            ));
        } else {
            now_num += 1;
            if let Some((position, item)) = step_items.next() {
                if let ItemKind::Step { number, text } = &item.kind {
                    let selected = position == frame.cursor;
                    let highlighted_link = selected.then_some(frame.link);
                    let start = lines.len();
                    lines.extend(corrected_step_item_lines(
                        number,
                        text.trim().ends_with(':'),
                        &step.words,
                        &item.links,
                        selected,
                        highlighted_link,
                        now_graph,
                        before_graph,
                        review,
                        theme,
                        pane_width,
                    ));
                    let end = lines.len();
                    if selected {
                        *selected_range = Some((start, end));
                    }
                }
            }
        }
        emit_corrected_steps(
            &step.steps,
            depth + 1,
            step_items,
            frame,
            now_graph,
            before_graph,
            review,
            theme,
            pane_width,
            lines,
            selected_range,
        );
    }
}

fn columns(area: Rect) -> (Rect, Option<Rect>) {
    if area.width < PREVIEW_MIN_WIDTH {
        let main_w = area.width.min(MAIN_MAX);
        let offset = area.width.saturating_sub(main_w) / 2;
        return (
            Rect {
                x: area.x + offset,
                y: area.y,
                width: main_w,
                height: area.height,
            },
            None,
        );
    }
    let main_w = (area.width * MAIN_SHARE / 100).min(MAIN_MAX);
    let rest = area.width.saturating_sub(main_w);
    let preview_w = rest.saturating_sub(PREVIEW_REST_MARGIN).min(PREVIEW_MAX);
    let total = main_w + PREVIEW_GAP + preview_w;
    let offset = area.width.saturating_sub(total) / 2;
    let main_rect = Rect {
        x: area.x + offset,
        y: area.y,
        width: main_w,
        height: area.height,
    };
    let preview_rect = Rect {
        x: main_rect.x + main_w + PREVIEW_GAP,
        y: area.y,
        width: preview_w,
        height: area.height,
    };
    (main_rect, Some(preview_rect))
}

fn draw_body(frame: &mut Frame, area: Rect, app: &App, theme: Theme) {
    let top_pad = if frame.area().height >= DOC_TOP_PAD_MIN_HEIGHT {
        DOC_TOP_PAD_LARGE
    } else {
        DOC_TOP_PAD_SMALL
    }
    .min(area.height);
    let doc_area = Rect {
        y: area.y + top_pad,
        height: area.height.saturating_sub(top_pad),
        ..area
    };
    let (main, side) = columns(doc_area);
    if main.width == 0 || main.height == 0 {
        return;
    }
    let text_width = main.width.saturating_sub(1);
    let doc = document_lines(app, theme, usize::from(main.width), usize::from(text_width));
    let view_h = usize::from(main.height);
    let total_lines = doc.lines.len();
    let max_scroll = total_lines.saturating_sub(view_h);
    let mut scroll = usize::from(app.scroll()).min(max_scroll);
    if let Some((sel_start, sel_end)) = doc.selected_range {
        if sel_end > scroll + view_h {
            scroll = sel_end.saturating_sub(view_h);
        }
        if sel_start < scroll {
            scroll = sel_start;
        }
    }
    let visible: Vec<Line<'static>> = doc.lines.into_iter().skip(scroll).take(view_h).collect();
    frame.render_widget(Paragraph::new(visible), main);
    if doc.selected_in_gutter && main.x >= area.x + GUTTER_WIDTH {
        if let Some((sel_start, sel_end)) = doc.selected_range {
            let sel_style = theme.cursor_style();
            let gutter_x = main.x - GUTTER_WIDTH;
            let buf = frame.buffer_mut();
            for line_idx in sel_start.max(scroll)..sel_end.min(scroll + view_h) {
                let y = main.y + u16::try_from(line_idx - scroll).unwrap_or(0);
                for x in gutter_x..main.x {
                    if let Some(cell) = buf.cell_mut((x, y)) {
                        if let Some(bg) = sel_style.bg {
                            cell.set_bg(bg);
                        }
                        if sel_style.add_modifier.contains(Modifier::REVERSED) {
                            cell.set_style(Style::default().add_modifier(Modifier::REVERSED));
                        }
                    }
                }
                if let Some(cell) = buf.cell_mut((gutter_x, y)) {
                    cell.set_symbol("▌");
                    if theme.color {
                        if let Some(fg) = color(Role::Rose) {
                            cell.set_fg(fg);
                        }
                    }
                }
            }
        }
    }
    overflow_marks(frame, main, scroll > 0, scroll < max_scroll, theme);

    if let Some(preview) = side.filter(|_| !matches!(app.target(), Target::Removed(_))) {
        let preview_y = doc
            .selected_range
            .map(|(start, _)| start)
            .or(doc.first_item_line)
            .map_or(main.y, |line| {
                main.y + u16::try_from(line.saturating_sub(scroll)).unwrap_or(u16::MAX)
            })
            .min(main.y + main.height);
        let preview_area = Rect {
            y: preview_y,
            height: (main.y + main.height).saturating_sub(preview_y),
            ..preview
        };
        draw_preview(frame, preview_area, app, theme);
    }
}

fn draw_preview(frame: &mut Frame, area: Rect, app: &App, theme: Theme) {
    if area.width < 6 || area.height < 4 {
        return;
    }
    let app_items = app.items();
    let inner_width = usize::from(area.width.saturating_sub(4));
    let Some(mut preview) = preview_content(
        &app.view(),
        app_items.get(app.cursor()),
        app.link(),
        theme,
        inner_width,
    ) else {
        return;
    };
    let avail_inner_rows = usize::from(area.height.saturating_sub(3));
    if avail_inner_rows == 0 {
        return;
    }
    let total_rows = preview.lines.len();
    let shown_rows = total_rows.min(avail_inner_rows);
    if total_rows > avail_inner_rows {
        preview.lines.truncate(avail_inner_rows);
        if let Some(last) = preview.lines.last_mut() {
            let dim = theme.style(Role::Dim);
            let mut text: String = last.spans.iter().flat_map(|s| s.content.chars()).collect();
            while text.chars().count() >= inner_width && !text.is_empty() {
                text.pop();
            }
            text.push(TRUNCATION_MARK);
            *last = Line::styled(text, dim);
        }
    }
    let panel_h = u16::try_from(shown_rows + 3)
        .unwrap_or(u16::MAX)
        .min(area.height);
    let panel_rect = Rect {
        height: panel_h,
        ..area
    };
    let faint = theme.style(Role::Faint);
    let mut block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(faint)
        .padding(Padding::new(1, 1, 1, 0));
    if let Some((name, kind)) = preview.title {
        let name_style = if theme.color {
            Style::default()
                .fg(ratatui::style::Color::White)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().add_modifier(Modifier::BOLD)
        };
        let mut title_spans = vec![Span::styled("─ ", faint)];
        let tag = kind.map(|label| kind_tag_span(label, theme));
        let overhead = 4 + tag.as_ref().map_or(0, |s| 3 + s.width());
        let max_name = usize::from(area.width).saturating_sub(overhead);
        let shown_name = if name.chars().count() > max_name {
            let mut s: String = name.chars().take(max_name.saturating_sub(1)).collect();
            if max_name > 0 {
                s.push(TRUNCATION_MARK);
            }
            s
        } else {
            name
        };
        title_spans.push(Span::styled(shown_name, name_style));
        if let Some(tag_span) = tag {
            title_spans.push(Span::styled(" ─ ", faint));
            title_spans.push(tag_span);
        }
        title_spans.push(Span::styled(" ─", faint));
        block = block.title(Line::from(title_spans));
    }
    frame.render_widget(Paragraph::new(preview.lines).block(block), panel_rect);
}

fn draw_system(frame: &mut Frame, area: Rect, app: &App, theme: Theme) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let terminal = frame.area();
    let show_rose = terminal.width >= LOGO_MIN_WIDTH && terminal.height >= LOGO_MIN_HEIGHT;
    let rose_w = u16::try_from(ROSE_WIDTH).unwrap_or(u16::MAX);
    let rose_h = u16::try_from(ROSE.len()).unwrap_or(u16::MAX);

    let (rose_x, col_x, col_w) = if show_rose {
        let avail_col = area
            .width
            .saturating_sub(2 * ROSE_MARGIN + rose_w + SYSTEM_GAP);
        let col_w = avail_col.min(SYSTEM_COL_MAX);
        let total_w = rose_w + SYSTEM_GAP + col_w;
        let start_x = area.x + ROSE_MARGIN.max(area.width.saturating_sub(total_w) / 2);
        (start_x, start_x + rose_w + SYSTEM_GAP, col_w)
    } else {
        let gutter = GUTTER_WIDTH.min(area.width.saturating_sub(1));
        (0, area.x + gutter, area.width - gutter)
    };
    if col_w == 0 {
        return;
    }

    let view = app.view();
    let waiting = app.snapshot().map.is_waiting();
    let cursor = app.frame().cursor;
    let bold = Style::default().add_modifier(Modifier::BOLD);
    let dim = theme.style(Role::Dim);

    let (title, sys_text_lines, stats_lines, area_rows, selected_area_id) = if waiting {
        let map = &app.snapshot().map;
        if (!map.areas.is_empty() || !map.data.is_empty()) && app.is_writing(app.now_frame()) {
            let mut lines = Vec::new();
            if let Some(pct) = app.snapshot().coverage.percent() {
                lines.push(Line::raw(format!("{pct}% of the code mapped so far.")));
                lines.push(Line::default());
            }
            lines.push(Line::raw(
                "The map shows here once the agent describes the system.",
            ));
            let mut stats_lines = Vec::new();
            let linked = system_linked_areas(app.snapshot());
            if !linked.is_empty() {
                stats_lines.push(Line::styled(progress_line(app.snapshot(), &linked), dim));
            }
            (
                "Your mapping agent is writing the map".to_string(),
                lines,
                stats_lines,
                Vec::new(),
                None,
            )
        } else if let Some((modified, surveyed_lines)) = app.snapshot().survey {
            let elapsed = std::time::SystemTime::now()
                .duration_since(modified)
                .unwrap_or_default();
            let started = if elapsed.as_secs() < 60 {
                "Started less than a minute ago.".to_string()
            } else {
                format!("Started {} min ago.", elapsed.as_secs() / 60)
            };
            let line_word = if surveyed_lines == 1 { "line" } else { "lines" };
            let lines = vec![
                Line::raw(format!(
                    "It surveyed {surveyed_lines} {line_word} of code and is planning the map."
                )),
                Line::default(),
                Line::styled(started, dim),
            ];
            (
                "Your agent is studying the code".to_string(),
                lines,
                Vec::new(),
                Vec::new(),
                None,
            )
        } else {
            let prompt_line = if app.map_prompt_copied() {
                "Paste the copied prompt into your mapping agent."
            } else {
                "Press u to copy the prompt for your mapping agent."
            };
            let lines = vec![
                Line::raw(prompt_line),
                Line::default(),
                Line::raw("This screen follows the agent as it writes the map."),
            ];
            (
                "Waiting for your mapping agent".to_string(),
                lines,
                Vec::new(),
                Vec::new(),
                None,
            )
        }
    } else {
        let node = view.node(&Target::System).expect("system always exists");
        let status = view.status(&Target::System);
        let state = app.map_state();
        let notes = match state {
            MapState::Writing => Notes {
                unfinished: false,
                problem_count: 0,
                unmapped: app.unmapped(),
            },
            MapState::Unfinished => Notes {
                unfinished: true,
                problem_count: 0,
                unmapped: app.unmapped(),
            },
            MapState::Problems(n) => Notes {
                unfinished: false,
                problem_count: n,
                unmapped: app.unmapped(),
            },
            MapState::Drifted | MapState::Matches => Notes {
                unfinished: false,
                problem_count: app.problem_count(),
                unmapped: app.unmapped(),
            },
        };
        let text_groups = [
            banner(None, status, theme),
            prose_lines(&node.paragraphs, theme),
            system_notes(notes),
        ];
        let mut sys_text_lines = Vec::new();
        for group in text_groups.into_iter().filter(|group| !group.is_empty()) {
            if !sys_text_lines.is_empty() {
                sys_text_lines.push(Line::default());
            }
            sys_text_lines.extend(group);
        }

        let mut stats_lines = vec![system_map_line(&view, state, theme)];

        let app_items = app.items();
        let mut area_entries: Vec<(String, String, Status)> = Vec::new();
        let mut selected_area_id: Option<String> = None;
        for (idx, item) in app_items.iter().enumerate() {
            if let ItemKind::Child(Target::Area(id)) = &item.kind {
                let area_name = view
                    .node(&Target::Area(id.clone()))
                    .map_or(String::new(), |n| n.name.into_owned());
                let item_status = item
                    .links
                    .first()
                    .and_then(|l| l.status)
                    .unwrap_or(Status::Fresh);
                if idx == cursor {
                    selected_area_id = Some(id.clone());
                }
                area_entries.push((id.clone(), area_name, item_status));
            }
        }

        let area_rows: Vec<Line<'static>> = area_entries
            .into_iter()
            .map(|(id, name, item_status)| {
                let mut spans = vec![Span::styled(name, bold)];
                match state {
                    MapState::Writing => {
                        let area_state = top_level_area_state(app.snapshot(), &id);
                        spans.push(Span::raw("  "));
                        spans.push(Span::styled(area_state, dim));
                    }
                    MapState::Unfinished => {
                        let area_state = match top_level_area_state(app.snapshot(), &id) {
                            "being written" => "not finished",
                            other => other,
                        };
                        spans.push(Span::raw("  "));
                        spans.push(Span::styled(area_state, dim));
                    }
                    MapState::Problems(_) => {
                        let count = area_problem_count(app.snapshot(), &id);
                        if count > 0 {
                            let label = if count == 1 {
                                "1 problem".to_string()
                            } else {
                                format!("{count} problems")
                            };
                            spans.push(Span::raw("  "));
                            spans.push(Span::styled(label, dim));
                        }
                    }
                    MapState::Matches | MapState::Drifted => {
                        if item_status != Status::Fresh {
                            spans.push(Span::raw(" "));
                            spans.push(Span::styled(
                                status_mark(item_status),
                                theme.style(status_role(item_status)),
                            ));
                        }
                    }
                }
                Line::from(spans)
            })
            .collect();

        if matches!(state, MapState::Writing | MapState::Unfinished) {
            let linked = system_linked_areas(app.snapshot());
            if !linked.is_empty() {
                stats_lines.push(Line::styled(progress_line(app.snapshot(), &linked), dim));
            }
        }

        (
            node.name.into_owned(),
            sys_text_lines,
            stats_lines,
            area_rows,
            selected_area_id,
        )
    };

    let title_lines = wrap_spans(
        vec![Span::styled(
            title,
            theme.style(Role::Rose).add_modifier(Modifier::BOLD),
        )],
        0,
        usize::from(col_w),
    );
    let stats_lines: Vec<Line<'static>> = stats_lines
        .into_iter()
        .flat_map(|line| {
            let base = line.style;
            let spans = line
                .spans
                .into_iter()
                .map(|span| Span::styled(span.content, base.patch(span.style)))
                .collect();
            wrap_spans(spans, 0, usize::from(col_w))
        })
        .collect();

    let header_h = title_lines.len() + 2;
    let stats_h = stats_lines.len();
    let areas_h = if area_rows.is_empty() {
        0
    } else {
        1 + area_rows.len()
    };
    let text_gap_h = usize::from(!sys_text_lines.is_empty() && (stats_h > 0 || areas_h > 0));
    let fixed_h = header_h + text_gap_h + stats_h + areas_h;
    let avail_text_h = usize::from(area.height).saturating_sub(fixed_h);

    let (sys_text_para, sys_text_rows, shown_text_h) = if sys_text_lines.is_empty() {
        (None, 0, 0)
    } else {
        let para = Paragraph::new(sys_text_lines.clone()).wrap(Wrap { trim: false });
        let rows = para.line_count(col_w);
        if rows <= avail_text_h {
            (Some(para), rows, rows)
        } else {
            let narrow = Paragraph::new(sys_text_lines).wrap(Wrap { trim: false });
            let narrow_rows = narrow.line_count(col_w.saturating_sub(1));
            (Some(narrow), narrow_rows, avail_text_h)
        }
    };

    let base_col_h = fixed_h + shown_text_h;
    let remaining = usize::from(area.height).saturating_sub(base_col_h);
    let sentence_para = if remaining >= 2 {
        selected_area_id
            .as_deref()
            .and_then(|id| view.node(&Target::Area(id.to_string())))
            .and_then(|area_node| area_node.paragraphs.first().map(|p| first_sentence(p)))
            .filter(|s| !s.is_empty())
            .map(|s| {
                let para = Paragraph::new(Line::styled(s, dim.add_modifier(Modifier::ITALIC)))
                    .wrap(Wrap { trim: false });
                let rows = para.line_count(col_w);
                (para, rows)
            })
            .filter(|(_, rows)| *rows > 0)
    } else {
        None
    };
    let sentence_h = sentence_para
        .as_ref()
        .map_or(0, |(_, rows)| 1 + (*rows).min(remaining - 1));
    let col_h = base_col_h + sentence_h;
    let comp_h = if show_rose {
        usize::from(rose_h).max(col_h)
    } else {
        col_h
    };
    let comp_y = area.y
        + area
            .height
            .saturating_sub(u16::try_from(comp_h).unwrap_or(u16::MAX))
            / 2;
    let col_y = comp_y + u16::try_from(comp_h.saturating_sub(col_h) / 2).unwrap_or(0);

    if show_rose {
        let rose_y =
            comp_y + u16::try_from(comp_h.saturating_sub(usize::from(rose_h)) / 2).unwrap_or(0);
        let rose_rect = Rect {
            x: rose_x,
            y: rose_y,
            width: rose_w.min((area.x + area.width).saturating_sub(rose_x)),
            height: rose_h.min((area.y + area.height).saturating_sub(rose_y)),
        };
        frame.render_widget(Paragraph::new(rose_lines(theme)), rose_rect);
    }

    let mut y = col_y;
    let limit_y = area.y + area.height;
    if y < limit_y {
        let h = u16::try_from(title_lines.len())
            .unwrap_or(u16::MAX)
            .min(limit_y - y);
        frame.render_widget(
            Paragraph::new(title_lines),
            Rect {
                x: col_x,
                y,
                width: col_w,
                height: h,
            },
        );
        y += h;
    }
    if y < limit_y {
        frame.render_widget(
            Paragraph::new(Line::styled(
                "─".repeat(usize::from(col_w)),
                theme.style(Role::Faint),
            )),
            Rect {
                x: col_x,
                y,
                width: col_w,
                height: 1,
            },
        );
        y += 2;
    }
    if let Some(para) = sys_text_para {
        if shown_text_h > 0 && y < limit_y {
            let h = u16::try_from(shown_text_h)
                .unwrap_or(u16::MAX)
                .min(limit_y - y);
            let text_rect = Rect {
                x: col_x,
                y,
                width: col_w,
                height: h,
            };
            if sys_text_rows > shown_text_h {
                draw_wrapped_text(frame, text_rect, para, sys_text_rows, app.scroll(), theme);
            } else {
                frame.render_widget(para, text_rect);
            }
            y += h + 1;
        } else if y < limit_y {
            y += 1;
        }
    }
    if y < limit_y && !stats_lines.is_empty() {
        let h = u16::try_from(stats_h).unwrap_or(u16::MAX).min(limit_y - y);
        frame.render_widget(
            Paragraph::new(stats_lines),
            Rect {
                x: col_x,
                y,
                width: col_w,
                height: h,
            },
        );
        y += h;
    }
    if !area_rows.is_empty() && y < limit_y {
        y += 1;
        for (idx, line) in area_rows.into_iter().enumerate() {
            if y >= limit_y {
                break;
            }
            frame.render_widget(
                Paragraph::new(line),
                Rect {
                    x: col_x,
                    y,
                    width: col_w,
                    height: 1,
                },
            );
            if idx == cursor {
                let sel_style = theme.cursor_style();
                let gutter_x = col_x.saturating_sub(GUTTER_WIDTH);
                let buf = frame.buffer_mut();
                for x in gutter_x..col_x + col_w {
                    if let Some(cell) = buf.cell_mut((x, y)) {
                        if let Some(bg) = sel_style.bg {
                            cell.set_bg(bg);
                        }
                        if sel_style.add_modifier.contains(Modifier::REVERSED) {
                            cell.set_style(Style::default().add_modifier(Modifier::REVERSED));
                        }
                    }
                }
                if col_x >= area.x + GUTTER_WIDTH {
                    if let Some(cell) = buf.cell_mut((gutter_x, y)) {
                        cell.set_symbol("▌");
                        if theme.color {
                            if let Some(fg) = color(Role::Rose) {
                                cell.set_fg(fg);
                            }
                        }
                    }
                }
            }
            y += 1;
        }
    }
    if let Some((para, _)) = sentence_para {
        if sentence_h > 1 && y + 1 < limit_y {
            y += 1;
            let h = u16::try_from(sentence_h - 1)
                .unwrap_or(u16::MAX)
                .min(limit_y - y);
            frame.render_widget(
                para,
                Rect {
                    x: col_x,
                    y,
                    width: col_w,
                    height: h,
                },
            );
        }
    }
}

fn draw_wrapped_text(
    frame: &mut Frame,
    area: Rect,
    text: Paragraph<'_>,
    total_lines: usize,
    scroll: u16,
    theme: Theme,
) {
    let text_area = Rect {
        width: area.width.saturating_sub(1),
        ..area
    };
    let max_scroll =
        u16::try_from(total_lines.saturating_sub(area.height.into())).unwrap_or(u16::MAX);
    let clamped = scroll.min(max_scroll);
    frame.render_widget(text.scroll((clamped, 0)), text_area);
    overflow_marks(frame, area, clamped > 0, clamped < max_scroll, theme);
}

fn overflow_marks(frame: &mut Frame, area: Rect, up: bool, down: bool, theme: Theme) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let dim = theme.style(Role::Dim);
    let x = area.x + area.width - 1;
    if up {
        frame.render_widget(
            Span::styled("↑", dim),
            Rect {
                x,
                y: area.y,
                width: 1,
                height: 1,
            },
        );
    }
    if down {
        frame.render_widget(
            Span::styled("↓", dim),
            Rect {
                x,
                y: area.y + area.height - 1,
                width: 1,
                height: 1,
            },
        );
    }
}

fn draw_bottom_bar(frame: &mut Frame, bar: Rect, app: &App, theme: Theme) {
    if bar.width == 0 || bar.height == 0 {
        return;
    }
    if theme.color {
        let buf = frame.buffer_mut();
        for x in bar.x..bar.x + bar.width {
            if let Some(cell) = buf.cell_mut((x, bar.y)) {
                cell.set_bg(BG_BAR);
            }
        }
    }
    let (left, right) = bottom_bar(app, theme);
    let row_w = usize::from(bar.width);
    let left_w = left.width();
    let right_w = right.width();

    if left_w > 0 {
        frame.render_widget(Paragraph::new(left), bar);
    }
    if right_w > 0 {
        let available = if left_w > 0 {
            row_w.saturating_sub(left_w + 2)
        } else {
            row_w
        };
        if available > 0 {
            let w = u16::try_from(right_w.min(available)).unwrap_or(u16::MAX);
            let right_area = Rect {
                x: bar.x + bar.width - w,
                y: bar.y,
                width: w,
                height: 1,
            };
            frame.render_widget(Paragraph::new(right), right_area);
        }
    }
}

fn bottom_bar(app: &App, theme: Theme) -> (Line<'static>, Line<'static>) {
    let badge_style = if theme.color {
        Style::default()
            .fg(ratatui::style::Color::White)
            .bg(color(Role::Rose).expect("rose has color"))
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().add_modifier(Modifier::BOLD)
    };
    let mut left_spans = vec![Span::styled(BADGE_TEXT, badge_style)];

    let mut right_spans: Vec<Span<'static>> = if *app.target() == Target::Review {
        review_bar_status(app, theme)
    } else if let Some(spinner) = app.spinner_frame(app.now_frame()) {
        let text = if app.snapshot().is_studying() {
            " your agent is studying the code".to_string()
        } else {
            let linked = system_linked_areas(app.snapshot());
            if linked.is_empty() {
                " your agent is writing the map".to_string()
            } else {
                let done = linked.iter().filter(|(_, state)| *state == "done").count();
                let total = linked.len();
                format!(" your agent is writing the map · {done} of {total} areas done")
            }
        };
        vec![
            Span::styled(spinner.to_string(), theme.style(Role::Rose)),
            Span::styled(text, theme.style(Role::Dim)),
        ]
    } else if let Some(idle) = app.idle_for(app.now_frame()).filter(|_| {
        matches!(app.target(), Target::System) && app.map_state() == MapState::Unfinished
    }) {
        let mins = idle.as_secs() / 60;
        vec![Span::styled(
            format!(" the map is not finished · last change {mins} min ago"),
            theme.style(Role::Dim),
        )]
    } else {
        let target = app.target();
        let status_span = if matches!(target, Target::System) {
            system_bar_status(app, theme)
        } else if matches!(target, Target::Removed(_)) {
            Span::styled("page was removed", theme.style(Role::Dim))
        } else if let Target::Area(id) = target {
            let count = if app.status() == Status::Fresh {
                area_problem_count(app.snapshot(), id)
            } else {
                0
            };
            if count == 0 {
                bar_status(app.view().own_status(target), app.status(), theme)
            } else {
                match app.map_state() {
                    MapState::Writing => {
                        Span::styled("● this area is being written", theme.style(Role::Dim))
                    }
                    MapState::Unfinished => {
                        Span::styled("● this area is not finished", theme.style(Role::Dim))
                    }
                    _ => match count {
                        1 => Span::raw("● 1 problem in this area"),
                        n => Span::raw(format!("● {n} problems in this area")),
                    },
                }
            }
        } else {
            bar_status(app.view().own_status(target), app.status(), theme)
        };
        vec![status_span]
    };

    if app.drift_only() {
        right_spans.push(Span::raw("  "));
        right_spans.push(Span::styled(
            "[drift only]",
            Style::default().add_modifier(Modifier::BOLD),
        ));
    }
    let right = Line::from(right_spans);

    if let Some(message) = app.message() {
        left_spans.push(Span::raw(" "));
        left_spans.push(Span::raw(message.to_string()));
    }

    (Line::from(left_spans), right)
}

fn review_bar_status(app: &App, theme: Theme) -> Vec<Span<'static>> {
    let Some(review) = app.review() else {
        return Vec::new();
    };
    if let Some(cmp) = review.comparison() {
        let count = cmp.changed.len();
        let noun = if count == 1 {
            "changed page"
        } else {
            "changed pages"
        };
        let flags = review.flag_count();
        let text = if flags > 0 {
            let flag_noun = if flags == 1 { "flag" } else { "flags" };
            format!("{count} {noun} · {flags} {flag_noun}")
        } else {
            format!("{count} {noun}")
        };
        return vec![Span::styled(text, theme.style(Role::Dim))];
    }
    let checklist = review.checklist();
    let total = checklist.len();
    let done = checklist
        .iter()
        .filter(|(_, _, _, p)| *p == Progress::Done)
        .count();
    let mut spans = Vec::new();
    if let Some(spinner) = app.spinner_frame(app.now_frame()) {
        spans.push(Span::styled(format!("{spinner} "), theme.style(Role::Rose)));
    }
    spans.push(Span::styled(
        format!("{done} of {total} pages done"),
        theme.style(Role::Dim),
    ));
    spans
}

fn system_bar_status(app: &App, theme: Theme) -> Span<'static> {
    if app.snapshot().map.is_waiting() {
        return Span::styled("● waiting for your agent", theme.style(Role::Dim));
    }
    match app.map_state() {
        MapState::Matches => Span::styled("● matches the code", theme.style(Role::Fresh)),
        MapState::Writing => Span::styled("● the map is being written", theme.style(Role::Dim)),
        MapState::Unfinished => Span::styled("● the map is not finished", theme.style(Role::Dim)),
        MapState::Problems(1) => Span::raw("● 1 problem in the map"),
        MapState::Problems(n) => Span::raw(format!("● {n} problems in the map")),
        MapState::Drifted => {
            let (_fresh, stale, broken) = app.summary();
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
            Span::styled(format!("● {}", parts.join(", ")), theme.style(worst))
        }
    }
}

fn bar_status(own: Option<Status>, rolled_up: Status, theme: Theme) -> Span<'static> {
    let (status, mark, words) = match (own, rolled_up) {
        (_, Status::Fresh) => (Status::Fresh, "●", "page matches the code"),
        (Some(Status::Pending), _) => (
            Status::Pending,
            status_mark(Status::Pending),
            "page is not finished",
        ),
        (Some(Status::Stale), _) => (Status::Stale, "●", "page is out of date"),
        (Some(Status::Broken), _) => (Status::Broken, "●", "page is broken"),
        (_, Status::Pending) => (
            Status::Pending,
            status_mark(Status::Pending),
            "something inside is not finished",
        ),
        (_, Status::Stale) => (Status::Stale, "●", "something inside is out of date"),
        (_, Status::Broken) => (Status::Broken, "●", "something inside is broken"),
    };
    Span::styled(format!("{mark} {words}"), theme.style(status_role(status)))
}

fn truncate_left(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    if max_chars == 0 {
        return String::new();
    }
    let skip = count - (max_chars - 1);
    let mut out = String::with_capacity(max_chars);
    out.push(TRUNCATION_MARK);
    out.extend(text.chars().skip(skip));
    out
}

fn draw_help(frame: &mut Frame, app: &App, theme: Theme) {
    let frame_area = frame.area();
    let area = Rect {
        x: frame_area.x + frame_area.width.saturating_sub(HELP_WIDTH) / 2,
        y: frame_area.y + frame_area.height.saturating_sub(HELP_HEIGHT) / 2,
        width: HELP_WIDTH.min(frame_area.width),
        height: HELP_HEIGHT.min(frame_area.height),
    };
    let in_review = app.review().is_some();
    let mut lines: Vec<Line> = KEYS
        .iter()
        .map(|&key| {
            let line = if in_review && key == NORMAL_REVIEW_KEY {
                IN_REVIEW_PAGE_KEY
            } else {
                key
            };
            Line::raw(line)
        })
        .collect();
    lines.push(Line::default());
    if in_review {
        if theme.color {
            lines.push(Line::from(Span::styled(
                "added",
                Style::default().bg(REVIEW_ADDED_BG),
            )));
            lines.push(Line::from(Span::styled(
                "removed",
                Style::default()
                    .bg(REVIEW_REMOVED_BG)
                    .add_modifier(Modifier::CROSSED_OUT),
            )));
            lines.push(Line::from(Span::styled(
                "leads to a change",
                theme.style(Role::Link).bg(REVIEW_CHANGED_BG),
            )));
            lines.push(Line::from(Span::styled(
                "⚑ the change's map disagrees",
                Style::default().fg(REVIEW_CHANGED_FG),
            )));
        } else {
            lines.push(Line::raw("{+added+}"));
            lines.push(Line::raw("[-removed-]"));
            lines.push(Line::raw("[!] the change's map disagrees"));
        }
        lines.extend(
            LEGEND[LEGEND_ROLE_START..]
                .iter()
                .map(|&(role, text)| Line::styled(text, theme.style(role))),
        );
    } else {
        lines.extend(
            LEGEND
                .iter()
                .map(|&(role, text)| Line::styled(text, theme.style(role))),
        );
    }
    let rose = theme.style(Role::Rose);
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines).block(
            Block::bordered()
                .padding(Padding::new(1, 1, 1, 0))
                .title(Span::styled(" rosetta ", rose))
                .border_style(rose),
        ),
        area,
    );
}

fn draw_finder(frame: &mut Frame, body: Rect, app: &App, finder: &Finder, theme: Theme) {
    frame.render_widget(Clear, body);
    let area = if body.width >= 4 {
        Rect {
            x: body.x + 1,
            y: body.y,
            width: body.width - 2,
            height: body.height,
        }
    } else {
        body
    };
    let rose = theme.style(Role::Rose);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(rose)
        .title(Span::styled(" find ", rose));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.width < 4 || inner.height < 3 {
        return;
    }

    let mut query_spans = vec![
        Span::raw(" "),
        Span::styled("› ", rose),
        Span::raw(finder.query.clone()),
    ];
    if finder.is_insert() {
        query_spans.push(Span::styled("▏", rose));
    }
    frame.render_widget(
        Paragraph::new(Line::from(query_spans)),
        Rect {
            x: inner.x,
            y: inner.y,
            width: inner.width,
            height: 1,
        },
    );

    let rule_w = inner.width.saturating_sub(2);
    frame.render_widget(
        Paragraph::new(Line::styled(
            "─".repeat(usize::from(rule_w)),
            theme.style(Role::Faint),
        )),
        Rect {
            x: inner.x + 1,
            y: inner.y + 1,
            width: rule_w,
            height: 1,
        },
    );

    let body = Rect {
        x: inner.x,
        y: inner.y + 2,
        width: inner.width,
        height: inner.height - 2,
    };
    let left_w = body.width / 2;
    let divider_x = body.x + left_w;
    let faint = theme.style(Role::Faint);
    let buf = frame.buffer_mut();
    for y in body.y..body.y + body.height {
        if let Some(cell) = buf.cell_mut((divider_x, y)) {
            cell.set_symbol("│");
            cell.set_style(faint);
        }
    }

    draw_finder_results(
        frame,
        Rect {
            x: body.x,
            y: body.y,
            width: left_w,
            height: body.height,
        },
        finder,
        theme,
    );

    let right_x = divider_x + 1;
    let right_w = body.width.saturating_sub(left_w + 1);
    if right_w > 2 {
        draw_finder_preview(
            frame,
            Rect {
                x: right_x + 1,
                y: body.y,
                width: right_w - 2,
                height: body.height,
            },
            app,
            finder,
            theme,
        );
    }
}

fn draw_finder_results(frame: &mut Frame, area: Rect, finder: &Finder, theme: Theme) {
    if area.width < 3 || area.height == 0 {
        return;
    }
    let visible = usize::from(area.height);
    let scroll = if finder.selection >= visible {
        finder.selection + 1 - visible
    } else {
        0
    };
    let faint = theme.style(Role::Faint);
    let dim = theme.style(Role::Dim);
    let rose = theme.style(Role::Rose);
    let cursor_style = theme.cursor_style();
    let content_w = usize::from(area.width.saturating_sub(3));

    for (idx, result) in finder.results.iter().enumerate().skip(scroll).take(visible) {
        let selected = idx == finder.selection;
        let y = area.y + u16::try_from(idx - scroll).unwrap_or(0);
        if selected {
            let buf = frame.buffer_mut();
            for x in area.x..area.x + area.width {
                if let Some(cell) = buf.cell_mut((x, y)) {
                    cell.set_style(cursor_style);
                }
            }
            if let Some(cell) = buf.cell_mut((area.x, y)) {
                cell.set_symbol("▌");
                cell.set_style(cursor_style.patch(rose));
            }
        }

        let mut spans: Vec<Span<'static>> = Vec::new();
        if finder.is_tree() {
            if result.depth > 0 {
                spans.push(Span::raw("  ".repeat(result.depth)));
            }
            if result.expandable {
                let mark = if result.expanded { "▾ " } else { "▸ " };
                spans.push(Span::styled(mark, dim));
            } else {
                spans.push(Span::raw("  "));
            }
        }

        let name_style = match result.kind {
            Some(Kind::Data) => theme.style(Role::Data),
            Some(Kind::Entry | Kind::Operation) => theme.style(Role::Link),
            None => Style::default().add_modifier(Modifier::BOLD),
        };
        spans.push(Span::styled(result.name.clone(), name_style));

        if !finder.is_tree() && !result.from.is_empty() {
            let used: usize = spans.iter().map(|s| s.content.chars().count()).sum();
            let from_len = result.from.chars().count();
            if content_w > used + 2 + from_len {
                let pad = content_w - used - from_len;
                spans.push(Span::raw(" ".repeat(pad)));
                spans.push(Span::styled(result.from.clone(), faint));
            }
        }

        if selected {
            for span in &mut spans {
                span.style = cursor_style.patch(span.style);
            }
        }

        frame.render_widget(
            Paragraph::new(Line::from(spans)),
            Rect {
                x: area.x + 2,
                y,
                width: area.width.saturating_sub(2),
                height: 1,
            },
        );
    }
}

fn draw_finder_preview(frame: &mut Frame, area: Rect, app: &App, finder: &Finder, theme: Theme) {
    let Some(selected) = finder.selected() else {
        return;
    };
    let view = app.view();
    let width = usize::from(area.width);
    let Some(preview) = preview_target(&view, &selected.target, theme, width) else {
        return;
    };
    let title_style = if theme.color {
        Style::default()
            .fg(ratatui::style::Color::White)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().add_modifier(Modifier::BOLD)
    };
    let mut title_spans = vec![Span::styled(preview.name, title_style)];
    if let Some(label) = preview.label {
        title_spans.push(Span::raw("  "));
        title_spans.push(kind_tag_span(label, theme));
    }
    let mut lines = vec![Line::from(title_spans)];

    let path = view.canonical_path(&selected.target);
    let above: Vec<String> = path
        .iter()
        .skip(1)
        .take(path.len().saturating_sub(2))
        .filter_map(|t| view.node(t).map(|n| n.name.replace('`', "")))
        .collect();
    if !above.is_empty() {
        lines.extend(wrap_spans(
            vec![Span::styled(
                above.join(BREADCRUMB_SEP),
                theme.style(Role::Faint),
            )],
            0,
            width,
        ));
    }

    for group in preview.groups.into_iter().filter(|g| !g.is_empty()) {
        lines.push(Line::default());
        lines.extend(group);
    }

    frame.render_widget(Paragraph::new(lines), area);
}

fn progress_line(snapshot: &super::load::Snapshot, linked: &[(String, &'static str)]) -> String {
    let total = linked.len();
    let done = linked.iter().filter(|(_, state)| *state == "done").count();
    if done == total && snapshot.map.swarm.is_some() {
        return "Checking the whole map".to_string();
    }
    let pages = snapshot
        .anchors
        .procedures
        .values()
        .filter(|sources| !sources.is_empty())
        .count();
    let page_word = if pages == 1 { "page" } else { "pages" };
    format!("{done} of {total} areas done · {pages} {page_word} written")
}

fn top_level_area_state(snapshot: &super::load::Snapshot, id: &str) -> &'static str {
    let Some(area) = snapshot.map.areas.iter().find(|a| a.id == id) else {
        return "not started";
    };
    if !subtree_has_page(snapshot, area) {
        return "not started";
    }
    let is_done = match &snapshot.map.swarm {
        Some(sections) => {
            let prefix = format!("{id}/");
            let mut has_section = false;
            let mut all_done = true;
            for section in sections {
                if section.area == id || section.area.starts_with(&prefix) {
                    has_section = true;
                    if !area_is_done(snapshot, &section.area) {
                        all_done = false;
                        break;
                    }
                }
            }
            if has_section {
                all_done
            } else {
                subtree_is_done(snapshot, area)
            }
        }
        None => subtree_is_done(snapshot, area),
    };
    if is_done {
        "done"
    } else {
        "being written"
    }
}

fn area_problem_count(snapshot: &super::load::Snapshot, id: &str) -> usize {
    let Some(area) = find_area_by_id(&snapshot.map.areas, id) else {
        return 0;
    };
    let mut files = std::collections::HashSet::new();
    collect_area_files(area, &mut files);
    snapshot
        .problems
        .iter()
        .filter(|p| files.contains(&p.file))
        .count()
}

fn collect_area_files(area: &Area, files: &mut std::collections::HashSet<String>) {
    files.insert(area.file.clone());
    files.insert(format!(".rosetta/data/{}.md", area.id.replace('/', "-")));
    for sub in &area.areas {
        collect_area_files(sub, files);
    }
}

fn find_area_by_id<'a>(areas: &'a [Area], id: &str) -> Option<&'a Area> {
    for area in areas {
        if area.id == id {
            return Some(area);
        }
        if let Some(found) = find_area_by_id(&area.areas, id) {
            return Some(found);
        }
    }
    None
}

fn area_is_done(snapshot: &super::load::Snapshot, id: &str) -> bool {
    crate::swarm::area_failures(
        &snapshot.map,
        &snapshot.report,
        &snapshot.problems,
        &snapshot.unmapped,
        &snapshot.anchors,
        id,
    )
    .is_some_and(|failures| failures.is_empty())
}

fn subtree_is_done(snapshot: &super::load::Snapshot, area: &Area) -> bool {
    area_is_done(snapshot, &area.id) && area.areas.iter().all(|sub| subtree_is_done(snapshot, sub))
}

fn system_linked_areas(snapshot: &super::load::Snapshot) -> Vec<(String, &'static str)> {
    if let Some(sections) = &snapshot.map.swarm {
        return sections
            .iter()
            .map(|section| {
                let found = find_area_by_id(&snapshot.map.areas, &section.area);
                let name = found
                    .map(|a| a.name.clone())
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| section.area.clone());
                let state = match found {
                    None => "not started",
                    Some(area) if !area_has_page(snapshot, area) => "not started",
                    Some(_) if area_is_done(snapshot, &section.area) => "done",
                    Some(_) => "being written",
                };
                (name, state)
            })
            .collect();
    }
    let Some(system) = &snapshot.map.system else {
        return Vec::new();
    };
    system_area_links(system)
        .into_iter()
        .map(|(text, target)| {
            let state = match snapshot.map.areas.iter().find(|a| a.id == target) {
                None => "not started",
                Some(area) if !subtree_has_page(snapshot, area) => "not started",
                Some(area) if subtree_is_done(snapshot, area) => "done",
                Some(_) => "being written",
            };
            (text, state)
        })
        .collect()
}
