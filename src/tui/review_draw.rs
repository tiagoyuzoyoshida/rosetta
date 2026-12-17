use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph};
use ratatui::Frame;

use crate::map::{inline, Graph, Inline, Kind, PageRef, Step};
use crate::review::{Change, ChangeMapState, Comparison, CorrectedStep, Listed, Mark, Word};

use super::app::App;
use super::review::{Picker, Progress, Review};
use super::rose::{rose_lines, ROSE, ROSE_WIDTH};
use super::style::{
    Role, Theme, REVIEW_ADDED_BG, REVIEW_ADDED_FG, REVIEW_CHANGED_BG, REVIEW_CHANGED_FG,
    REVIEW_REMOVED_BG, REVIEW_REMOVED_FG,
};
use super::text::{kind_tag_span, wrap_spans, wrap_with_cont, STEP_GUIDE};
use super::ui::breadcrumb_line;
use super::view::{Link, Target};

const REVIEW_MAX_WIDTH: u16 = 140;
const REVIEW_SIDE_MARGIN: u16 = 2;
const DOC_TOP_PAD_SMALL: u16 = 1;
const DOC_TOP_PAD_LARGE: u16 = 3;
const DOC_TOP_PAD_MIN_HEIGHT: u16 = 30;
const LOGO_MIN_WIDTH: u16 = 80;
const LOGO_MIN_HEIGHT: u16 = 20;
const SYSTEM_COL_MAX: u16 = 64;
const SYSTEM_GAP: u16 = 4;
const ROSE_MARGIN: u16 = 2;
const BREADCRUMB_SEP: &str = " › ";

pub fn draw_picker(frame: &mut Frame, body: Rect, picker: &Picker, theme: Theme) {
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
        .title(Span::styled(" review ", rose.add_modifier(Modifier::BOLD)));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.width < 4 || inner.height < 3 {
        return;
    }

    let query_line = Line::from(vec![
        Span::raw(" "),
        Span::styled("› ", rose),
        Span::raw(picker.query.clone()),
        Span::styled("▏", rose),
    ]);
    frame.render_widget(
        Paragraph::new(query_line),
        Rect {
            x: inner.x,
            y: inner.y,
            width: inner.width,
            height: 1,
        },
    );

    let msg_rows = u16::from(picker.message.is_some());
    let show_hint = picker.nothing_staged && inner.height > 2 + msg_rows;
    let hint_rows = u16::from(show_hint);
    let list_h = inner.height.saturating_sub(2 + hint_rows + msg_rows);
    let list_y = inner.y + 2 + hint_rows;
    let visible = picker.visible();
    let dim = theme.style(Role::Dim);
    let bold = Style::default().add_modifier(Modifier::BOLD);
    let cursor_style = theme.cursor_style();
    let content_w = usize::from(inner.width.saturating_sub(3));

    if show_hint {
        let hint = truncate_tail(
            "Nothing is staged. Stage the changes you want reviewed with git add.",
            content_w,
        );
        frame.render_widget(
            Paragraph::new(Line::styled(hint, dim)),
            Rect {
                x: inner.x + 2,
                y: inner.y + 2,
                width: inner.width.saturating_sub(2),
                height: 1,
            },
        );
    }

    if visible.is_empty() && !picker.query.is_empty() && list_h > 0 {
        let prompt = truncate_tail(&format!("Enter reviews {}", picker.query), content_w);
        frame.render_widget(
            Paragraph::new(Line::styled(prompt, dim)),
            Rect {
                x: inner.x + 2,
                y: list_y,
                width: inner.width.saturating_sub(2),
                height: 1,
            },
        );
    } else if list_h > 0 {
        let max_rows = usize::from(list_h);
        let scroll = if picker.selected >= max_rows {
            picker.selected + 1 - max_rows
        } else {
            0
        };
        for (idx, entry) in visible.iter().enumerate().skip(scroll).take(max_rows) {
            let selected = idx == picker.selected;
            let y = list_y + u16::try_from(idx - scroll).unwrap_or(0);
            if selected {
                let buf = frame.buffer_mut();
                for x in inner.x..inner.x + inner.width {
                    if let Some(cell) = buf.cell_mut((x, y)) {
                        cell.set_style(cursor_style);
                    }
                }
                if let Some(cell) = buf.cell_mut((inner.x, y)) {
                    cell.set_symbol("▌");
                    cell.set_style(cursor_style.patch(rose));
                }
            }
            let mut spans = picker_entry_spans(entry, content_w, bold, dim);
            if selected {
                for span in &mut spans {
                    span.style = cursor_style.patch(span.style);
                }
            }
            frame.render_widget(
                Paragraph::new(Line::from(spans)),
                Rect {
                    x: inner.x + 2,
                    y,
                    width: inner.width.saturating_sub(2),
                    height: 1,
                },
            );
        }
    }

    if let Some(message) = &picker.message {
        let msg_y = inner.y + inner.height - 1;
        let msg_w = usize::from(inner.width.saturating_sub(2));
        frame.render_widget(
            Paragraph::new(Line::raw(truncate_tail(message, msg_w))),
            Rect {
                x: inner.x + 1,
                y: msg_y,
                width: inner.width.saturating_sub(2),
                height: 1,
            },
        );
    }
}

fn picker_entry_spans(
    entry: &super::review::PickerEntry,
    max_width: usize,
    bold: Style,
    dim: Style,
) -> Vec<Span<'static>> {
    if max_width == 0 {
        return Vec::new();
    }
    let label_len = entry.label.chars().count();
    if label_len >= max_width || entry.detail.is_empty() {
        return vec![Span::styled(truncate_tail(&entry.label, max_width), bold)];
    }
    let mut spans = vec![Span::styled(entry.label.clone(), bold)];
    let rem = max_width - label_len;
    if rem <= 2 {
        return spans;
    }
    spans.push(Span::raw("  "));
    spans.push(Span::styled(truncate_tail(&entry.detail, rem - 2), dim));
    spans
}

fn truncate_tail(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let cut: String = text.chars().take(max_chars - 1).collect();
    format!("{cut}…")
}

pub fn draw_review(frame: &mut Frame, area: Rect, app: &App, theme: Theme) {
    let Some(review) = app.review() else {
        return;
    };
    if area.width == 0 || area.height == 0 {
        return;
    }
    let Some(comparison) = review.comparison() else {
        draw_waiting(frame, area, app, theme);
        return;
    };

    let top_pad = if frame.area().height >= DOC_TOP_PAD_MIN_HEIGHT {
        DOC_TOP_PAD_LARGE
    } else {
        DOC_TOP_PAD_SMALL
    }
    .min(area.height);
    let width = area
        .width
        .saturating_sub(REVIEW_SIDE_MARGIN * 2)
        .min(REVIEW_MAX_WIDTH);
    if width == 0 {
        return;
    }
    let x = area.x + area.width.saturating_sub(width) / 2;
    let mut y = area.y + top_pad;
    let bottom = area.y + area.height;

    let mut header: Vec<Line<'static>> = Vec::new();
    header.push(breadcrumb_line(app, theme, usize::from(width)));
    header.push(Line::default());

    let bold = Style::default().add_modifier(Modifier::BOLD);
    let dim = theme.style(Role::Dim);
    let mut title_spans = vec![
        Span::styled("What this change does", bold),
        Span::raw("  "),
        Span::styled(format!("{} + {}", review.branch(), review.change()), dim),
    ];
    let mut title_notes: Vec<&str> = Vec::new();
    if review.writing() {
        title_notes.push("Writing corrections");
    }
    if review.checking() {
        title_notes.push("Checking the change's map");
    }
    if !title_notes.is_empty() {
        title_spans.push(Span::raw("  "));
        title_spans.push(Span::styled(title_notes.join(" · "), dim));
    }
    header.push(Line::from(title_spans));
    header.push(Line::default());

    let header_h = u16::try_from(header.len()).unwrap_or(u16::MAX);
    let shown_header_h = header_h.min(bottom.saturating_sub(y));
    if shown_header_h > 0 {
        frame.render_widget(
            Paragraph::new(header),
            Rect {
                x,
                y,
                width,
                height: shown_header_h,
            },
        );
        y += shown_header_h;
    }

    let mut footer_lines: Vec<String> = Vec::new();
    if !review.also_flags().is_empty() {
        footer_lines.push(format!(
            "The change's map also flags: {}",
            review.also_flags().join(" · ")
        ));
    }
    if let Some(sentence) = code_only_sentence(comparison) {
        footer_lines.push(sentence);
    }
    if review.change_map_state() == ChangeMapState::Same {
        footer_lines.push("The change did not update the map.".to_string());
    }
    let footer_h: u16 = if footer_lines.is_empty() {
        0
    } else {
        u16::try_from(footer_lines.len() + 1).unwrap_or(u16::MAX)
    };
    let frame_h = bottom.saturating_sub(y).saturating_sub(footer_h);
    if frame_h >= 3 {
        let frame_rect = Rect {
            x,
            y,
            width,
            height: frame_h,
        };
        draw_changes_frame(frame, frame_rect, app, review, theme);
        y += frame_h;
    }

    for (i, line) in footer_lines.iter().enumerate() {
        let line_y = y + 1 + u16::try_from(i).unwrap_or(0);
        if line_y < bottom {
            frame.render_widget(
                Paragraph::new(Line::styled(line.clone(), dim)),
                Rect {
                    x,
                    y: line_y,
                    width,
                    height: 1,
                },
            );
        }
    }
}

fn draw_waiting(frame: &mut Frame, area: Rect, app: &App, theme: Theme) {
    let Some(review) = app.review() else {
        return;
    };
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
        let gutter = 2u16.min(area.width.saturating_sub(1));
        (0, area.x + gutter, area.width - gutter)
    };
    if col_w == 0 {
        return;
    }

    let checklist = review.checklist();
    let total = checklist.len();
    let done = checklist
        .iter()
        .filter(|(_, _, _, p)| *p == Progress::Done)
        .count();
    let dim = theme.style(Role::Dim);

    let mut lines = wrap_spans(
        vec![Span::styled(
            "Your agent is preparing the review",
            theme.style(Role::Rose).add_modifier(Modifier::BOLD),
        )],
        0,
        usize::from(col_w),
    );
    lines.extend(wrap_spans(
        vec![Span::styled(
            format!("{} + {}", review.branch(), review.change()),
            dim,
        )],
        0,
        usize::from(col_w),
    ));
    lines.push(Line::default());
    lines.push(Line::styled(format!("{done} of {total} pages done"), dim));

    let max_rows = usize::from(area.height).saturating_sub(lines.len());
    if total <= max_rows {
        for (_, name, kind, progress) in checklist {
            lines.push(checklist_row_line(name, kind, progress, theme));
        }
    } else if max_rows >= 1 {
        let shown = max_rows - 1;
        for (_, name, kind, progress) in checklist.into_iter().take(shown) {
            lines.push(checklist_row_line(name, kind, progress, theme));
        }
        lines.push(Line::styled(format!("and {} more", total - shown), dim));
    }

    let col_h = lines.len();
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

    let avail_h = (area.y + area.height).saturating_sub(col_y);
    frame.render_widget(
        Paragraph::new(lines),
        Rect {
            x: col_x,
            y: col_y,
            width: col_w,
            height: avail_h.min(u16::try_from(col_h).unwrap_or(u16::MAX)),
        },
    );
}

fn checklist_row_line(name: String, kind: Kind, progress: Progress, theme: Theme) -> Line<'static> {
    let label = match progress {
        Progress::Waiting => "waiting",
        Progress::Rewriting => "being rewritten",
        Progress::Done => "done",
    };
    Line::from(vec![
        Span::styled(name, theme.link_style(Some(kind), false)),
        Span::raw("  "),
        Span::styled(label, theme.style(Role::Dim)),
    ])
}

fn draw_changes_frame(frame: &mut Frame, area: Rect, app: &App, review: &Review, theme: Theme) {
    let rose = theme.style(Role::Rose);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(rose)
        .title(Span::styled(" changes ", rose.add_modifier(Modifier::BOLD)));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.width < 4 || inner.height == 0 {
        return;
    }

    let rows = review.rows();
    if rows.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::styled(
                "This change does not change what any page says.",
                theme.style(Role::Dim),
            )),
            Rect {
                x: inner.x + 1,
                y: inner.y,
                width: inner.width.saturating_sub(2),
                height: 1,
            },
        );
        return;
    }

    let left_w = inner.width / 2;
    let divider_x = inner.x + left_w;
    let faint = theme.style(Role::Faint);
    let buf = frame.buffer_mut();
    for y in inner.y..inner.y + inner.height {
        if let Some(cell) = buf.cell_mut((divider_x, y)) {
            cell.set_symbol("│");
            cell.set_style(faint);
        }
    }

    draw_changed_list(
        frame,
        Rect {
            x: inner.x,
            y: inner.y,
            width: left_w,
            height: inner.height,
        },
        rows,
        review,
        theme,
    );

    let right_x = divider_x + 1;
    let right_w = inner.width.saturating_sub(left_w + 1);
    if right_w > 2 {
        if let Some(selected) = rows.get(review.cursor()) {
            draw_review_preview(
                frame,
                Rect {
                    x: right_x + 1,
                    y: inner.y,
                    width: right_w - 2,
                    height: inner.height,
                },
                app,
                review,
                selected,
                theme,
            );
        }
    }
}

fn draw_changed_list(
    frame: &mut Frame,
    area: Rect,
    rows: &[Listed],
    review: &Review,
    theme: Theme,
) {
    if area.width < 3 || area.height == 0 {
        return;
    }

    let cursor = review.cursor();
    let visible_h = usize::from(area.height);
    let scroll = (cursor + 1).saturating_sub(visible_h).min(cursor);

    let faint = theme.style(Role::Faint);
    let rose = theme.style(Role::Rose);
    let cursor_style = theme.cursor_style();
    let content_w = usize::from(area.width.saturating_sub(3));

    for (line_pos, (row_idx, row)) in rows
        .iter()
        .enumerate()
        .skip(scroll)
        .take(visible_h)
        .enumerate()
    {
        let y = area.y + u16::try_from(line_pos).unwrap_or(0);
        let selected = row_idx == cursor;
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

        let mut spans: Vec<Span<'static>> = vec![Span::styled(
            row.name.clone(),
            theme.link_style(Some(row.kind), false),
        )];

        let flag_span = if review.flags_of(&row.id).is_empty() {
            None
        } else if theme.color {
            Some(Span::styled("⚑", Style::default().fg(REVIEW_CHANGED_FG)))
        } else {
            Some(Span::raw("[!]"))
        };
        let flag_w = flag_span
            .as_ref()
            .map_or(0, |s| s.content.chars().count() + 1);
        let name_w: usize = spans.iter().map(|s| s.content.chars().count()).sum();
        if !row.path.is_empty() {
            let max_loc_w = content_w.saturating_sub(name_w + flag_w);
            if max_loc_w > 2 {
                let loc = format!("in {}", row.path.join(BREADCRUMB_SEP));
                let avail = max_loc_w - 2;
                let shown = if loc.chars().count() <= avail {
                    loc
                } else {
                    let cut: String = loc.chars().take(avail.saturating_sub(1)).collect();
                    format!("{cut}…")
                };
                spans.push(Span::raw("  "));
                spans.push(Span::styled(shown, faint));
            }
        }

        if let Some(flag) = flag_span {
            let used: usize = spans.iter().map(|s| s.content.chars().count()).sum();
            let flag_len = flag.content.chars().count();
            if content_w > used + flag_len {
                spans.push(Span::raw(" ".repeat(content_w - used - flag_len)));
            } else {
                spans.push(Span::raw(" "));
            }
            spans.push(flag);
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

fn draw_review_preview(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    review: &Review,
    row: &Listed,
    theme: Theme,
) {
    let width = usize::from(area.width);
    let height = usize::from(area.height);
    if width == 0 || height == 0 {
        return;
    }

    let now_graph = Graph::new(&app.snapshot().map);
    let before_graph = Graph::new(review.before());
    let change_graph = review.change_map().map(Graph::new);
    let showing_change = review.showing_change_version() && change_graph.is_some();

    let title_style = if theme.color {
        Style::default()
            .fg(Color::White)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().add_modifier(Modifier::BOLD)
    };
    let mut lines = Vec::new();
    if showing_change {
        lines.push(Line::styled("The change's map", theme.style(Role::Dim)));
    }
    let title_spans = if showing_change {
        let proc = change_graph.as_ref().and_then(|g| g.procedure(&row.id));
        let name = proc.map_or_else(|| row.name.clone(), |p| p.name.clone());
        let kind = proc.map_or(row.kind, |p| p.kind);
        vec![
            Span::styled(name, title_style),
            Span::raw("  "),
            kind_tag_span(kind_label(kind), theme),
        ]
    } else {
        vec![
            Span::styled(row.name.clone(), title_style),
            Span::raw("  "),
            kind_tag_span(kind_label(row.kind), theme),
            Span::raw(" "),
            change_tag_span(Change::Changed, theme),
        ]
    };
    lines.extend(wrap_spans(title_spans, 0, width));

    let path_graph = if showing_change {
        change_graph.as_ref().expect("checked above")
    } else {
        &now_graph
    };
    let path = path_graph.canonical_path(PageRef::Procedure(&row.id));
    let above: Vec<String> = path
        .iter()
        .skip(1)
        .take(path.len().saturating_sub(2))
        .filter_map(|p| page_name(path_graph, *p))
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

    let flags = review.flags_of(&row.id);
    if !flags.is_empty() {
        lines.push(Line::default());
        for flag in flags {
            lines.extend(wrap_spans(
                vec![Span::styled(
                    format!("⚑ {}", flag.text),
                    theme.style(Role::Dim),
                )],
                2,
                width,
            ));
        }
    }

    if let Some(cg) = change_graph.as_ref().filter(|_| showing_change) {
        if let Some(proc) = cg.procedure(&row.id) {
            if !proc.summary.is_empty() {
                lines.push(Line::default());
                let words = plain_words(&proc.summary);
                let summary_spans = render_words(&words, cg, cg, theme);
                lines.extend(wrap_spans(summary_spans, 0, width));
            }
            if !proc.steps.is_empty() {
                lines.push(Line::default());
                let steps = plain_steps(&proc.steps);
                push_corrected_steps(&steps, 0, width, cg, cg, theme, &mut lines);
            }
        } else {
            lines.push(Line::default());
            lines.push(Line::styled(
                "Not in the change's map.",
                theme.style(Role::Dim),
            ));
        }
    } else if let Some(corrected) = review.corrected(&row.id, &app.snapshot().map) {
        if !corrected.summary.is_empty() {
            lines.push(Line::default());
            let summary_spans = render_words(&corrected.summary, &now_graph, &before_graph, theme);
            lines.extend(wrap_spans(summary_spans, 0, width));
        }

        if !corrected.steps.is_empty() {
            lines.push(Line::default());
            push_corrected_steps(
                &corrected.steps,
                0,
                width,
                &now_graph,
                &before_graph,
                theme,
                &mut lines,
            );
        }
    }

    let appears_graph = if showing_change {
        change_graph.as_ref().expect("checked above")
    } else {
        &now_graph
    };
    let appears = appears_graph.appears_in(&row.id);
    if !appears.is_empty() {
        lines.push(Line::default());
        let mut spans = vec![Span::styled("Appears in  ", theme.style(Role::Dim))];
        for (i, proc) in appears.iter().enumerate() {
            if i > 0 {
                spans.push(Span::styled(" · ", theme.style(Role::Faint)));
            }
            spans.push(Span::styled(
                proc.name.clone(),
                theme.link_style(Some(proc.kind), false),
            ));
        }
        lines.extend(wrap_spans(spans, "Appears in  ".chars().count(), width));
    }

    if lines.len() > height {
        lines.truncate(height);
        if let Some(last) = lines.last_mut() {
            cut_with_ellipsis(last, width, theme);
        }
    }

    frame.render_widget(Paragraph::new(lines), area);
}

fn push_corrected_steps(
    steps: &[CorrectedStep],
    depth: usize,
    width: usize,
    now_graph: &Graph<'_>,
    before_graph: &Graph<'_>,
    theme: Theme,
    out: &mut Vec<Line<'static>>,
) {
    let faint = theme.style(Role::Faint);
    let dim = theme.style(Role::Dim);
    let mut now_num = 0usize;

    for step in steps {
        let mut spans = Vec::new();
        let mut cont = Vec::new();
        for _ in 0..depth {
            spans.push(Span::styled(STEP_GUIDE, faint));
            cont.push(('│', faint));
            cont.extend([(' ', Style::default()); 3]);
        }
        if step.mark == Mark::Removed {
            let pad_w = format!("{}. ", now_num.max(1)).chars().count();
            spans.push(Span::raw(" ".repeat(pad_w)));
            cont.extend(vec![(' ', Style::default()); pad_w]);
        } else {
            now_num += 1;
            let prefix = format!("{now_num}. ");
            cont.extend(vec![(' ', Style::default()); prefix.chars().count()]);
            spans.push(Span::styled(prefix, dim));
        }
        spans.extend(render_words(&step.words, now_graph, before_graph, theme));
        out.extend(wrap_with_cont(spans, &cont, width));

        push_corrected_steps(
            &step.steps,
            depth + 1,
            width,
            now_graph,
            before_graph,
            theme,
            out,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_corrected_words(
    words: &[Word],
    links: &[Link],
    highlighted: Option<usize>,
    control: bool,
    now_graph: &Graph<'_>,
    before_graph: Option<&Graph<'_>>,
    review: Option<&Review>,
    theme: Theme,
) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut prev_mark = Mark::Same;
    let mut link_idx = 0usize;

    for (i, word) in words.iter().enumerate() {
        if !theme.color && word.mark != prev_mark {
            close_no_color_mark(prev_mark, &mut spans);
        }
        if i > 0 {
            let space_style = if theme.color && prev_mark == Mark::Added && word.mark == Mark::Added
            {
                Style::default().bg(REVIEW_ADDED_BG)
            } else if theme.color && prev_mark == Mark::Removed && word.mark == Mark::Removed {
                Style::default()
                    .bg(REVIEW_REMOVED_BG)
                    .add_modifier(Modifier::CROSSED_OUT)
            } else {
                Style::default()
            };
            spans.push(Span::styled(" ", space_style));
        }
        if !theme.color && word.mark != prev_mark {
            open_no_color_mark(word.mark, &mut spans);
        }

        for run in inline(&word.text) {
            let mut span = match run {
                Inline::Plain(plain) => {
                    let base = if control {
                        theme.style(Role::Keyword)
                    } else {
                        Style::default()
                    };
                    Span::styled(plain, base)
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
                    Span::styled(label, term_style)
                }
                Inline::Link { text, target } => {
                    let (kind, is_hl) = if word.mark != Mark::Removed {
                        if let Some(link) = links
                            .get(link_idx)
                            .filter(|l| l.target == Target::Procedure(target.clone()))
                        {
                            let hl = highlighted == Some(link_idx);
                            link_idx += 1;
                            (link.kind, hl)
                        } else {
                            (lookup_kind(&target, now_graph, before_graph), false)
                        }
                    } else {
                        (lookup_kind(&target, now_graph, before_graph), false)
                    };
                    let mut style = theme.link_style(kind, is_hl);
                    if control && !is_hl {
                        style = style.add_modifier(Modifier::BOLD);
                    }
                    if theme.color && !is_hl {
                        match word.mark {
                            Mark::Same => {
                                if review.is_some_and(|r| r.marks_link(&target)) {
                                    style = style.bg(REVIEW_CHANGED_BG);
                                }
                            }
                            Mark::Added => {
                                style = style.bg(REVIEW_ADDED_BG);
                            }
                            Mark::Removed => {
                                style = style
                                    .bg(REVIEW_REMOVED_BG)
                                    .add_modifier(Modifier::CROSSED_OUT);
                            }
                        }
                    }
                    spans.push(Span::styled(text, style));
                    continue;
                }
            };
            if theme.color {
                match word.mark {
                    Mark::Same => {}
                    Mark::Removed => {
                        span.style = span
                            .style
                            .bg(REVIEW_REMOVED_BG)
                            .add_modifier(Modifier::CROSSED_OUT);
                    }
                    Mark::Added => {
                        span.style = span.style.bg(REVIEW_ADDED_BG);
                    }
                }
            }
            spans.push(span);
        }
        prev_mark = word.mark;
    }

    if !theme.color {
        close_no_color_mark(prev_mark, &mut spans);
    }
    spans
}

fn plain_words(text: &str) -> Vec<Word> {
    let mut words = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
            if bytes[i] == b'[' {
                if let Some(rel_end) = text[i..].find(')') {
                    let close_bracket = text[i..].find(']');
                    if close_bracket.is_some_and(|b| b < rel_end && &text[i + b..i + b + 2] == "](")
                    {
                        i += rel_end + 1;
                        continue;
                    }
                }
            }
            i += 1;
        }
        words.push(Word {
            text: text[start..i].to_string(),
            mark: Mark::Same,
        });
    }
    words
}

fn plain_steps(steps: &[Step]) -> Vec<CorrectedStep> {
    steps
        .iter()
        .map(|s| CorrectedStep {
            words: plain_words(&s.text),
            mark: Mark::Same,
            steps: plain_steps(&s.steps),
        })
        .collect()
}

fn lookup_kind(
    target: &str,
    now_graph: &Graph<'_>,
    before_graph: Option<&Graph<'_>>,
) -> Option<Kind> {
    now_graph
        .procedure(target)
        .or_else(|| before_graph.and_then(|g| g.procedure(target)))
        .map(|p| p.kind)
}

fn render_words(
    words: &[Word],
    now_graph: &Graph<'_>,
    before_graph: &Graph<'_>,
    theme: Theme,
) -> Vec<Span<'static>> {
    render_corrected_words(
        words,
        &[],
        None,
        false,
        now_graph,
        Some(before_graph),
        None,
        theme,
    )
}

fn open_no_color_mark(mark: Mark, spans: &mut Vec<Span<'static>>) {
    match mark {
        Mark::Removed => spans.push(Span::raw("[-")),
        Mark::Added => spans.push(Span::raw("{+")),
        Mark::Same => {}
    }
}

fn close_no_color_mark(mark: Mark, spans: &mut Vec<Span<'static>>) {
    match mark {
        Mark::Removed => spans.push(Span::raw("-]")),
        Mark::Added => spans.push(Span::raw("+}")),
        Mark::Same => {}
    }
}

pub(crate) fn change_tag_span(change: Change, theme: Theme) -> Span<'static> {
    if !theme.color {
        let label = match change {
            Change::Changed => "[changed]",
            Change::Added => "[added]",
            Change::Removed => "[removed]",
        };
        return Span::raw(label);
    }
    let (label, fg, bg) = match change {
        Change::Changed => (" changed ", REVIEW_CHANGED_FG, REVIEW_CHANGED_BG),
        Change::Added => (" added ", REVIEW_ADDED_FG, REVIEW_ADDED_BG),
        Change::Removed => (" removed ", REVIEW_REMOVED_FG, REVIEW_REMOVED_BG),
    };
    Span::styled(label, Style::default().fg(fg).bg(bg))
}

pub(crate) fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Entry => "entry point",
        Kind::Operation => "operation",
        Kind::Data => "data",
    }
}

fn page_name(graph: &Graph<'_>, page: PageRef<'_>) -> Option<String> {
    match page {
        PageRef::System => Some("System".to_string()),
        PageRef::Area(id) => graph.area(id).map(|a| a.name.clone()),
        PageRef::Procedure(id) => graph.procedure(id).map(|p| p.name.replace('`', "")),
    }
}

fn code_only_sentence(comparison: &Comparison) -> Option<String> {
    let n = comparison.code_only.len();
    if n == 0 {
        return None;
    }
    let noun = if n == 1 { "page" } else { "pages" };
    Some(format!(
        "{n} other {noun} had code edits that do not change what they do."
    ))
}

fn cut_with_ellipsis(line: &mut Line<'static>, width: usize, theme: Theme) {
    let mut kept = Vec::new();
    let mut used = 0usize;
    let limit = width.saturating_sub(1);
    for span in &line.spans {
        if used >= limit {
            break;
        }
        let take = limit - used;
        let count = span.content.chars().count();
        if count <= take {
            kept.push(span.clone());
            used += count;
        } else {
            let truncated: String = span.content.chars().take(take).collect();
            kept.push(Span::styled(truncated, span.style));
            break;
        }
    }
    kept.push(Span::styled("…", theme.style(Role::Dim)));
    line.spans = kept;
}
