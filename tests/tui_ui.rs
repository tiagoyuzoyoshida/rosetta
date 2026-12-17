use std::ffi::OsStr;
use std::time::{Duration, Instant, SystemTime};

use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};
use ratatui::text::Line;
use ratatui::Terminal;
use rosetta::anchor::{Anchors, Coverage, ProcedureCheck, Report, Status};
use rosetta::map::read::{read_area, read_data, read_system};
use rosetta::map::{Area, Map};
use rosetta::tui::app::{Action, App, Input, Paste, MAP_PROMPT};
use rosetta::tui::load::Snapshot;
use rosetta::tui::rose::{rose_lines, start_message, ROSE, ROSE_COLORS, ROSE_WIDTH};
use rosetta::tui::style::{
    color, status_mark, status_role, status_words, Role, Theme, BG_BAR, BG_SELECTION, BG_TAG,
    BG_TAG_DATA, ROLES,
};
use rosetta::tui::text::{inline_spans, system_notes, Notes};
use rosetta::tui::ui::draw;

const COLOR: Theme = Theme { color: true };
const NO_COLOR: Theme = Theme { color: false };

const A: &str = "# Alpha\n\nAlpha holds the Sub area and the E1 flow.\n\n## E1 flow\n\nWhen `e1()` runs, a `ledger` entry is written.\n\n1. Walk the dragon.\n2. [Run the shared part](a/shared-part) twice.\n3. Close the `ledger` now:\n   1. [Check the quota](a/quota-check) first.\n4. Finish.\n\n## E2 flow\n\nWhen `e2()` runs, the side path.\n\n1. [Run the shared part](a/shared-part) once.\n\n## Shared part\n\nShared by both flows.\n\n1. Go on.\n2. [Return to the start](a/e1-flow) again.\n\n## Quota check\n\nCounts the quota.\n\n1. Count it.\n";
const SUB: &str =
    "# Sub\n\nInner.\n\n## Sub entry\n\nWhen `sub()` runs, enters the sub area.\n\n1. Dig deep.\n";
const ZED: &str =
    "# Zed\n\nLast.\n\n## Lone\n\nWhen `lone()` runs, runs alone.\n\n1. Stand alone.\n";

fn area(id: &str, text: &str) -> Area {
    let (area, problems) = read_area(&format!(".rosetta/areas/{id}.md"), id, text);
    assert!(problems.is_empty(), "{problems:?}");
    area.unwrap()
}

fn check(id: &str, status: Status) -> ProcedureCheck {
    ProcedureCheck {
        id: id.to_string(),
        status,
        sources: Vec::new(),
    }
}

/// The quota check is out of date and the lone procedure is broken.
fn snapshot_with(problem_count: usize, unmapped: Vec<String>) -> Snapshot {
    let (system, _) = read_system(".rosetta/system.md", "# Shop\n\nSells things.\n");
    let mut alpha = area("a", A);
    alpha.areas.push(area("a/sub", SUB));
    Snapshot {
        map: Map {
            system,
            areas: vec![alpha, area("zed", ZED)],
            data: Vec::new(),
            swarm: None,
            problems: Vec::new(),
        },
        anchors: Anchors::default(),
        report: Report {
            procedures: vec![
                check("a/e1-flow", Status::Fresh),
                check("a/e2-flow", Status::Fresh),
                check("a/shared-part", Status::Fresh),
                check("a/quota-check", Status::Stale),
                check("a/sub/sub-entry", Status::Fresh),
                check("zed/lone", Status::Broken),
            ],
            ..Report::default()
        },
        problem_count,
        problems: Vec::new(),
        unmapped,
        coverage: Coverage::default(),
        survey: None,
    }
}

fn app() -> App {
    App::new(snapshot_with(0, Vec::new()))
}

fn app_at(inputs: &[Input]) -> App {
    let mut app = app();
    for input in inputs {
        app.handle(*input);
    }
    app
}

const TO_ALPHA: [Input; 1] = [Input::Open];
const TO_E1: [Input; 3] = [Input::Open, Input::Down, Input::Open];
/// E1 flow, then its step 2 into the shared part.
const TO_SHARED: [Input; 5] = [
    Input::Open,
    Input::Down,
    Input::Open,
    Input::Down,
    Input::Open,
];

/// E1 flow, then its step 3.1 into the quota check.
const TO_QUOTA: [Input; 7] = [
    Input::Open,
    Input::Down,
    Input::Open,
    Input::Down,
    Input::Down,
    Input::Down,
    Input::Open,
];

fn render(app: &App, theme: Theme, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| draw(frame, app, theme)).unwrap();
    terminal.backend().buffer().clone()
}

fn row_text(buffer: &Buffer, y: u16) -> String {
    (0..buffer.area.width)
        .map(|x| buffer[(x, y)].symbol())
        .collect()
}

fn screen(buffer: &Buffer) -> String {
    (0..buffer.area.height)
        .map(|y| row_text(buffer, y))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The first cell of `needle`, as (x, y). Every symbol on screen is one cell wide.
fn find(buffer: &Buffer, needle: &str) -> (u16, u16) {
    (0..buffer.area.height)
        .find_map(|y| {
            let row: Vec<char> = row_text(buffer, y).chars().collect();
            let wanted: Vec<char> = needle.chars().collect();
            let x = row.windows(wanted.len()).position(|w| w == wanted)?;
            Some((x as u16, y))
        })
        .unwrap_or_else(|| panic!("{needle:?} not on screen:\n{}", screen(buffer)))
}

fn fg_of(buffer: &Buffer, needle: &str) -> Color {
    buffer[find(buffer, needle)].fg
}

fn fg_count(buffer: &Buffer, role: Role) -> usize {
    let Some(fg) = color(role) else {
        return 0;
    };
    buffer.content().iter().filter(|cell| cell.fg == fg).count()
}

fn assert_role_cell(buffer: &Buffer, needle: &str, role: Role) {
    assert_eq!(Some(fg_of(buffer, needle)), color(role), "{needle}");
}

fn assert_absent(text: &str, names: &[&str]) {
    for name in names {
        assert!(!text.contains(name), "{name:?} on screen:\n{text}");
    }
}

#[test]
fn screen_shows_only_one_level() {
    let mut app = app();
    app.handle(Input::Down);
    let system = screen(&render(&app, COLOR, 80, 30));
    for shown in ["Alpha", "Zed"] {
        assert!(system.contains(shown), "{shown:?} missing:\n{system}");
    }
    assert_absent(
        &system,
        &[
            "Sub",
            "E1 flow",
            "E2 flow",
            "Sub entry",
            "Lone",
            "Walk the dragon",
            "Dig deep",
        ],
    );
    let alpha = screen(&render(&app_at(&TO_ALPHA), COLOR, 80, 30));
    for shown in ["Sub", "E1 flow", "E2 flow"] {
        assert!(alpha.contains(shown), "{shown:?} missing:\n{alpha}");
    }
    assert_absent(
        &alpha,
        &[
            "Sub entry",
            "Walk the dragon",
            "Run the shared part",
            "Dig deep",
            "Zed",
        ],
    );
}

#[test]
fn procedure_screen_shows_its_steps_but_not_those_of_linked_procedures() {
    let text = screen(&render(&app_at(&TO_E1), COLOR, 100, 30));
    assert!(text.contains("Walk the dragon"));
    assert!(text.contains("│   1. Check the quota ~ first."), "{text}");
    assert_absent(&text, &["Go on", "Count it", "Return to the start"]);
}

#[test]
fn title_bar_shows_the_path_and_the_status() {
    let buffer = render(&app_at(&TO_SHARED), COLOR, 100, 30);
    let crumb_row = row_text(&buffer, 3);
    assert!(crumb_row.contains("Shop › Alpha › E1 flow"), "{crumb_row}");
    assert!(!screen(&buffer).contains('✿'));
    let (crumb_x, _) = find(&buffer, "Shop › Alpha › E1 flow");
    let (name_x, _) = find(&buffer, "Shared part");
    assert_eq!(crumb_x, name_x);
    let (sep_x, sep_y) = find(&buffer, " › Alpha");
    assert_eq!(Some(buffer[(sep_x + 1, sep_y)].fg), color(Role::Faint));
    assert_role_cell(&buffer, "Alpha", Role::Dim);
    let name_row = row_text(&buffer, 5);
    assert!(name_row.contains("Shared part   operation "), "{name_row}");
}

#[test]
fn system_screen_has_no_winbar_and_shows_name_and_map_line() {
    let buf = render(&app(), COLOR, 100, 30);
    let top = row_text(&buf, 0);
    assert!(top.trim().is_empty(), "{top}");
    let text = screen(&buf);
    assert!(text.contains("Shop"), "{text}");
    assert!(text.contains("● 1 out of date, 1 broken"), "{text}");
}

#[test]
fn long_title_is_cut_from_the_left() {
    let row = row_text(&render(&app_at(&TO_SHARED), COLOR, 20, 25), 1);
    assert!(row.starts_with('…'), "{row}");
    assert!(row.contains("E1 flow"), "{row}");
}

#[test]
fn items_show_their_status_marks_without_counts() {
    let text = screen(&render(&app(), COLOR, 100, 30));
    assert!(text.contains("Alpha ~"));
    assert!(text.contains("Zed ✗"));
    assert!(!text.contains("entry point"));
    let alpha = screen(&render(&app_at(&TO_ALPHA), COLOR, 100, 30));
    assert!(alpha.contains("Sub"), "{alpha}");
    assert!(!alpha.contains("1 entry point"), "{alpha}");
    assert!(!alpha.contains('✓'), "{alpha}");
    assert!(alpha.contains("E1 flow ~"), "{alpha}");
    assert!(alpha.contains("E2 flow ~"), "{alpha}");
    let e1 = screen(&render(&app_at(&TO_E1), COLOR, 100, 30));
    assert!(e1.contains("2. Run the shared part ~ twice."), "{e1}");
    assert!(e1.contains("│   1. Check the quota ~ first."), "{e1}");
    let plain: Vec<&str> = e1
        .lines()
        .filter(|l| l.contains("Walk the dragon"))
        .collect();
    assert!(plain[0].contains("▌ 1. Walk the dragon."));
    assert!(!plain[0].contains('▸') && !plain[0].contains('✓'));
}

#[test]
fn nested_steps_are_indented_by_depth() {
    let text = screen(&render(&app_at(&TO_E1), COLOR, 100, 30));
    assert!(text.contains("  3. Close the ledger now:"), "{text}");
    assert!(text.contains("  │   1. Check the quota ~ first."), "{text}");
    let buffer = render(&app_at(&TO_E1), COLOR, 100, 30);
    let (px, _) = find(&buffer, "3. Close");
    let (gx, gy) = find(&buffer, "│   1. Check");
    assert_eq!(gx, px);
    assert_eq!(Some(buffer[(gx, gy)].fg), color(Role::Faint));
}

#[test]
fn no_from_line_in_body() {
    let buffer = render(&app_at(&TO_SHARED), COLOR, 140, 30);
    let text = screen(&buffer);
    assert!(!text.contains("from E1 flow"), "{text}");
    let ys: Vec<u16> = ["~ Something inside", "Shared by both flows."]
        .iter()
        .map(|needle| find(&buffer, needle).1)
        .collect();
    assert!(ys[0] < ys[1], "{ys:?}");
}

#[test]
fn body_splits_main_pane_and_preview_with_vertical_divider() {
    let mut app = app_at(&TO_E1);
    app.handle(Input::Down);
    let buffer = render(&app, COLOR, 120, 30);
    let (text_x, text_y) = find(&buffer, "When e1() runs");
    let (item_x, item_y) = find(&buffer, "1. Walk");
    let (_, cursor_y) = find(&buffer, "2. Run");
    let (panel_x, panel_y) = find(&buffer, "╭");
    let (_, bot_y) = find(&buffer, "╰");
    assert!(text_y < item_y);
    assert_eq!(panel_y, cursor_y);
    assert!(bot_y < 29);
    assert!(text_x < panel_x && item_x < panel_x);
    assert_eq!(Some(buffer[(panel_x, panel_y)].fg), color(Role::Faint));
}

#[test]
fn link_text_has_the_link_role_without_underline() {
    let buffer = render(&app_at(&TO_E1), COLOR, 100, 30);
    assert_role_cell(&buffer, "Run the shared part", Role::Link);
    let (lx, ly) = find(&buffer, "Run the shared part");
    assert!(!buffer[(lx, ly)].modifier.contains(Modifier::UNDERLINED));
    assert_ne!(Some(fg_of(&buffer, "twice.")), color(Role::Link));
}

#[test]
fn stale_banner_and_fresh_screen() {
    let buffer = render(&app_at(&TO_QUOTA), COLOR, 100, 30);
    assert_role_cell(&buffer, "~ Out of date", Role::Stale);
    let (x, y) = find(&buffer, "~ Out of date");
    assert!(buffer[(x, y)].modifier.contains(Modifier::BOLD));
    let sub = render(&app_at(&[Input::Open, Input::Open]), COLOR, 100, 30);
    assert_absent(
        &screen(&sub),
        &["Out of date", "Broken:", "Something inside"],
    );
}

#[test]
fn broken_inside_banner_on_the_system_screen() {
    let buffer = render(&app(), COLOR, 180, 30);
    assert_role_cell(&buffer, "✗ Something inside is broken.", Role::Broken);
    assert_absent(&screen(&buffer), &["Broken: the code"]);
}

#[test]
fn entry_point_with_fresh_anchors_over_stale_code_says_inside() {
    let buffer = render(&app_at(&TO_E1), COLOR, 180, 30);
    assert_role_cell(
        &buffer,
        "~ Something inside is out of date. Follow the marked items to find it.",
        Role::Stale,
    );
    assert_absent(&screen(&buffer), &["the code changed since"]);
}

#[test]
fn area_over_stale_code_says_inside() {
    let text = screen(&render(&app_at(&TO_ALPHA), COLOR, 100, 30));
    assert!(
        text.contains("~ Something inside is out of date."),
        "{text}"
    );
    assert_absent(&text, &["the code changed since"]);
}

#[test]
fn stale_procedure_itself_shows_its_own_banner() {
    let text = screen(&render(&app_at(&TO_QUOTA), COLOR, 180, 30));
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        normalized.contains("~ Out of date: the code changed since this text was written. Press u to copy the prompt for your agent."),
        "{text}"
    );
    assert_absent(&text, &["Something inside"]);
}

#[test]
fn system_notes_singular_and_plural() {
    let notes = |problem_count, unmapped: &[String]| {
        system_notes(Notes {
            unfinished: false,
            problem_count,
            unmapped,
        })
        .iter()
        .map(Line::to_string)
        .collect::<Vec<_>>()
    };
    assert!(notes(0, &[]).is_empty());
    assert_eq!(
        notes(1, &[]),
        ["The map has 1 problem. Press u to copy the prompt for your agent."]
    );
    assert_eq!(
        notes(3, &["src".to_string(), "docs".to_string()]),
        [
            "The map has 3 problems. Press u to copy the prompt for your agent.",
            "Not mapped yet: src, docs."
        ]
    );
}

#[test]
fn system_screen_shows_notes_and_area_screens_do_not() {
    let app = App::new(snapshot_with(2, vec!["src".to_string()]));
    let system = screen(&render(&app, COLOR, 120, 30));
    assert!(system.contains("The map has 2 problems."));
    assert!(system.contains("Not mapped yet: src."));
    let mut app = app;
    app.handle(Input::Open);
    let alpha = screen(&render(&app, COLOR, 120, 30));
    assert_absent(&alpha, &["The map has", "Not mapped yet"]);
}

#[test]
fn cursorline_uses_background_in_color_and_reversed_in_no_color() {
    let buffer = render(&app_at(&TO_ALPHA), COLOR, 100, 30);
    let (x, y) = find(&buffer, "▌ Sub");
    assert_eq!(buffer[(x, y)].bg, BG_SELECTION);
    assert!(!buffer[(x, y)].modifier.contains(Modifier::REVERSED));
    let (x, y) = find(&buffer, "  E1 flow");
    assert_eq!(buffer[(x, y)].bg, Color::Reset);

    let no_color = render(&app_at(&TO_ALPHA), NO_COLOR, 100, 30);
    let (x, y) = find(&no_color, "▌ Sub");
    assert!(no_color[(x, y)].modifier.contains(Modifier::REVERSED));
    assert_eq!(no_color[(x, y)].bg, Color::Reset);
    let (x, y) = find(&no_color, "  E1 flow");
    assert!(!no_color[(x, y)].modifier.contains(Modifier::REVERSED));
}

fn snapshot_of_area(id: &str, text: &str) -> Snapshot {
    let (system, _) = read_system(".rosetta/system.md", "# Shop\n\nSells things.\n");
    Snapshot {
        map: Map {
            system,
            areas: vec![area(id, text)],
            data: Vec::new(),
            swarm: None,
            problems: Vec::new(),
        },
        anchors: Anchors::default(),
        report: Report::default(),
        problem_count: 0,
        problems: Vec::new(),
        unmapped: Vec::new(),
        coverage: Coverage::default(),
        survey: None,
    }
}

const WRAPPING: &str = "# Wrap\n\nWraps.\n\n## Only flow\n\nWhen `go()` runs, runs.\n\n1. [Do a very long thing that needs several words to say, ending in zebra](wrap/inner)\n\n## Inner\n\nInside.\n\n1. Go.\n";

fn wrapping_app() -> App {
    let mut app = App::new(snapshot_of_area("wrap", WRAPPING));
    app.handle(Input::Open);
    app.handle(Input::Open);
    app
}

#[test]
fn long_step_wraps_under_its_text_and_keeps_its_marks() {
    let buffer = render(&wrapping_app(), COLOR, 40, 24);
    let shown = screen(&buffer);
    let (_, last) = find(&buffer, "zebra");
    let (_, first) = find(&buffer, "1. Do a very");
    assert!(last > first, "{shown}");
    let continuation = row_text(&buffer, last);
    assert!(continuation.starts_with("▌    "), "{shown}");
    assert!(!continuation.starts_with("▌     "), "{shown}");
    assert!(continuation.contains("zebra"), "{shown}");
}

#[test]
fn short_text_leaves_every_step_visible() {
    let steps: String = (1..=10).map(|n| format!("{n}. Do step {n}.\n")).collect();
    let text = format!("# Ten\n\nTen.\n\n## Only flow\n\nWhen `go()` runs, runs.\n\n{steps}");
    let mut app = App::new(snapshot_of_area("ten", &text));
    app.handle(Input::Open);
    app.handle(Input::Open);
    let shown = screen(&render(&app, COLOR, 80, 30));
    for n in 1..=10 {
        assert!(shown.contains(&format!("{n}. Do step {n}.")), "{shown}");
    }
}

#[test]
fn reversed_cursor_covers_every_line_of_a_wrapped_item() {
    let buffer = render(&wrapping_app(), NO_COLOR, 40, 24);
    let (x, first) = find(&buffer, "▌ 1. Do a very");
    let (zx, last) = find(&buffer, "zebra");
    assert!(last > first);
    assert!(buffer[(x, first)].modifier.contains(Modifier::REVERSED));
    assert!(buffer[(zx, last)].modifier.contains(Modifier::REVERSED));
}

#[test]
fn items_pane_always_visible() {
    let prose: String = (1..=30)
        .map(|n| format!("Paragraph {n} says things.\n\n"))
        .collect();
    let text = format!("# Long\n\n{prose}## Only flow\n\nWhen `go()` runs, runs.\n\n1. Go.\n");
    let mut app = App::new(snapshot_of_area("long", &text));
    app.handle(Input::Open);
    let shown = screen(&render(&app, COLOR, 80, 24));
    assert!(shown.contains("▌ Only flow"), "{shown}");
}

#[test]
fn area_without_entry_points_has_no_items() {
    let text = "# Helpers\n\nHelpers hold the Shared piece.\n\n## Shared piece\n\nUsed by others.\n\n1. Help.\n";
    let mut app = App::new(snapshot_of_area("helpers", text));
    app.handle(Input::Open);
    let shown = screen(&render(&app, COLOR, 80, 24));
    assert!(!shown.contains("▌ Shared piece"), "{shown}");
}

#[test]
fn paragraphs_are_separated() {
    let text = "# Two\n\nFirst paragraph.\n\nSecond paragraph.\n\n## Only flow\n\nWhen `go()` runs, runs.\n\n1. Go.\n";
    let mut app = App::new(snapshot_of_area("two", text));
    app.handle(Input::Open);
    let buffer = render(&app, COLOR, 80, 24);
    let first = find(&buffer, "First paragraph.").1;
    let second = find(&buffer, "Second paragraph.").1;
    let item = find(&buffer, "Only flow").1;
    assert_eq!(second - first, 2);
    assert!(second < item);
}

#[test]
fn fresh_screen_hides_up_to_date_and_shows_matches_the_code() {
    let mut snapshot = snapshot_of_area(
        "fresh",
        "# Fresh\n\nAll good.\n\n## Run\n\nWhen `run()` starts, runs.\n\n1. Step.\n",
    );
    snapshot.report.procedures = vec![check("fresh/run", Status::Fresh)];
    let mut app = App::new(snapshot);
    for width in [80, 120] {
        let buffer = render(&app, COLOR, width, 30);
        assert_absent(&row_text(&buffer, 0), &["up to date", "✓"]);
        assert_absent(&row_text(&buffer, 16), &["✓"]);
        let bar = row_text(&buffer, 29);
        assert!(bar.starts_with(" rosetta "), "{width}: {bar}");
        assert_absent(&bar, &["✿"]);
        assert!(
            bar.trim_end().ends_with("● matches the code"),
            "{width}: {bar}"
        );
    }
    app.handle(Input::Open);
    assert_absent(&screen(&render(&app, COLOR, 120, 30)), &["up to date", "✓"]);
}

#[test]
fn step_numbers_are_dim() {
    let buffer = render(&app_at(&TO_E1), COLOR, 100, 30);
    assert_role_cell(&buffer, "1. Walk", Role::Dim);
    assert_role_cell(&buffer, "1. Check", Role::Dim);
}

#[test]
fn statusline_shows_no_hints_and_nonzero_drift_counts_right() {
    for width in [80, 120] {
        let buffer = render(&app(), COLOR, width, 30);
        let bar = row_text(&buffer, 29);
        assert!(bar.starts_with(" rosetta "), "{width}: {bar}");
        assert!(
            bar.trim_end().ends_with("● 1 out of date, 1 broken"),
            "{width}: {bar}"
        );
        assert_absent(
            &bar,
            &["up to date", "✓", "drift only", "move", "? help", "✿"],
        );
    }
}

#[test]
fn bottom_bar_shows_status_only() {
    for width in [80, 120] {
        let buffer = render(&app_at(&[Input::ToggleDrift]), COLOR, width, 30);
        let drift_bar = row_text(&buffer, 29);
        assert!(drift_bar.starts_with(" rosetta "), "{width}: {drift_bar}");
        assert_absent(&drift_bar, &["✿"]);
        assert!(
            drift_bar
                .trim_end()
                .ends_with("● 1 out of date, 1 broken  [drift only]"),
            "{width}: {drift_bar}"
        );
    }

    let proc_buf = render(&app_at(&TO_E1), COLOR, 100, 30);
    let proc_bar = row_text(&proc_buf, 29);
    assert!(proc_bar.starts_with(" rosetta   "), "{proc_bar}");
    assert_absent(&proc_bar, &["Alpha", "E1 flow", "›", "✿"]);
    assert!(
        proc_bar
            .trim_end()
            .ends_with("● something inside is out of date"),
        "{proc_bar}"
    );
}

#[test]
fn bottom_bar_fresh_page_matches_the_code() {
    let buffer = render(
        &app_at(&[Input::Open, Input::Open, Input::Open]),
        COLOR,
        100,
        30,
    );
    let bar = row_text(&buffer, 29);
    assert!(bar.trim_end().ends_with("● page matches the code"), "{bar}");
    assert_role_cell(&buffer, "● page matches the code", Role::Fresh);
}

#[test]
fn bottom_bar_broken_page_says_page_is_broken() {
    let buffer = render(
        &app_at(&[Input::Down, Input::Open, Input::Open]),
        COLOR,
        100,
        30,
    );
    let bar = row_text(&buffer, 29);
    assert!(bar.trim_end().ends_with("● page is broken"), "{bar}");
    assert_role_cell(&buffer, "● page is broken", Role::Broken);
}

#[test]
fn bottom_bar_stale_page_says_page_is_out_of_date() {
    let buffer = render(&app_at(&TO_QUOTA), COLOR, 100, 30);
    let bar = row_text(&buffer, 29);
    assert!(bar.trim_end().ends_with("● page is out of date"), "{bar}");
    assert_role_cell(&buffer, "● page is out of date", Role::Stale);
}

#[test]
fn bottom_bar_area_with_stale_inside_says_something_inside_is_out_of_date() {
    let buffer = render(&app_at(&TO_ALPHA), COLOR, 100, 30);
    let bar = row_text(&buffer, 29);
    assert!(
        bar.trim_end()
            .ends_with("● something inside is out of date"),
        "{bar}"
    );
    assert_role_cell(&buffer, "● something inside is out of date", Role::Stale);
}

#[test]
fn bottom_bar_area_with_broken_inside_says_something_inside_is_broken() {
    let buffer = render(&app_at(&[Input::Down, Input::Open]), COLOR, 100, 30);
    let bar = row_text(&buffer, 29);
    assert!(
        bar.trim_end().ends_with("● something inside is broken"),
        "{bar}"
    );
    assert_role_cell(&buffer, "● something inside is broken", Role::Broken);
}

#[test]
fn bottom_bar_fresh_page_with_stale_inside_says_something_inside_is_out_of_date() {
    let buffer = render(&app_at(&TO_E1), COLOR, 100, 30);
    let bar = row_text(&buffer, 29);
    assert!(
        bar.trim_end()
            .ends_with("● something inside is out of date"),
        "{bar}"
    );
    assert_role_cell(&buffer, "● something inside is out of date", Role::Stale);
}

#[test]
fn help_overlay_lists_vim_keys_and_the_full_legend() {
    let buffer = render(&app_at(&[Input::ToggleHelp]), COLOR, 80, 30);
    let text = screen(&buffer);
    for expected in [
        " rosetta ",
        "j / k       move the cursor between lines",
        "h / l       move between links on the line",
        "L           enter the highlighted link",
        "H           back the way you came",
        "J / K       scroll the document",
        "/           find anywhere, or . for here",
        "r           review a change",
        "Esc         in a review, leave the review",
        "u           copy the prompt for your agent",
        "quit",
        "✓ up to date",
        "~ out of date",
        "✗ broken",
        "control",
        "operation",
        "data",
    ] {
        assert!(text.contains(expected), "{expected:?} missing:\n{text}");
    }
    assert_absent(
        &text,
        &[
            "held",
            "↑",
            "→",
            "←",
            "PgDn",
            "PgUp",
            "Verb of a step",
            "e           enter",
            "Ctrl-o",
            "normal:",
            "domain term",
            "e open",
            "control phrase:",
            "Operation link",
            "Data link",
        ],
    );
    let (kx, ky) = find(&buffer, "control");
    assert!(buffer[(kx, ky)].modifier.contains(Modifier::BOLD));
    assert_eq!(Some(buffer[(kx, ky)].fg), color(Role::Keyword));
    assert_eq!(buffer[(kx + "control".len() as u16, ky)].symbol(), " ");
    let (ox, oy) = find(&buffer, "operation");
    assert_eq!(Some(buffer[(ox, oy)].fg), color(Role::Link));
    assert_eq!(oy, ky + 1);
    assert_eq!(buffer[(ox + "operation".len() as u16, oy)].symbol(), " ");
    let (dx, dy) = find(&buffer, "data");
    assert_eq!(Some(buffer[(dx, dy)].fg), color(Role::Data));
    assert_eq!(dy, oy + 1);
    assert_eq!(buffer[(dx + "data".len() as u16, dy)].symbol(), " ");
    let (tx, ty) = find(&buffer, " rosetta ");
    assert_eq!(Some(buffer[(tx + 1, ty)].fg), color(Role::Rose));
    assert_eq!(Some(buffer[(tx - 1, ty)].fg), color(Role::Rose));
}

#[test]
fn help_overlay_has_inner_padding() {
    let buffer = render(&app_at(&[Input::ToggleHelp]), COLOR, 120, 34);
    let text = screen(&buffer);
    let (_, ty) = find(&buffer, " rosetta ");
    let (jx, jy) = find(&buffer, "j / k       move the cursor between lines");
    assert_eq!(jy, ty + 2);
    assert_eq!(buffer[(jx - 2, jy)].symbol(), "│");
    assert_eq!(buffer[(jx - 1, jy)].symbol(), " ");
    assert_eq!(buffer[(jx, jy)].symbol(), "j");
    assert_eq!(buffer[(jx, ty + 1)].symbol(), " ");
    for expected in [
        "✓ up to date",
        "~ out of date",
        "✗ broken",
        "control",
        "operation",
        "data",
    ] {
        assert!(text.contains(expected), "{expected:?} missing:\n{text}");
    }
    assert_absent(&text, &["held"]);
}

#[test]
fn help_legend_uses_every_role_except_rose() {
    let buffer = render(&app_at(&[Input::ToggleHelp]), COLOR, 100, 30);
    for role in ROLES {
        if matches!(role, Role::Rose | Role::Dim | Role::Faint) || color(role).is_none() {
            continue;
        }
        assert!(fg_count(&buffer, role) > 0, "{role:?} not in the legend");
    }
}

#[test]
fn long_wrapped_paragraph_scrolls_to_its_end() {
    let words: Vec<String> = (0..300).map(|i| format!("w{i:03}")).collect();
    let text = format!("# Shop\n\n{}\n", words.join(" "));
    let mut snapshot = snapshot_with(0, Vec::new());
    snapshot.map.system = read_system(".rosetta/system.md", &text).0;
    let mut app = App::new(snapshot);
    for _ in 0..500 {
        app.handle(Input::ScrollDown);
    }
    let buffer = render(&app, COLOR, 60, 15);
    let rendered = screen(&buffer);
    assert!(rendered.contains("w299"), "{rendered}");
    assert!(rendered.contains("Zed"), "{rendered}");
}

#[test]
fn palette_colors_are_distinct() {
    let expected = [
        (Role::Rose, Some(Color::Rgb(0xE0, 0x07, 0x15))),
        (Role::Fresh, Some(Color::Indexed(114))),
        (Role::Stale, Some(Color::Indexed(221))),
        (Role::Broken, Some(Color::Indexed(208))),
        (Role::Keyword, Some(Color::Rgb(0xA7, 0x79, 0xE9))),
        (Role::Term, None),
        (Role::Link, Some(Color::Rgb(0xF0, 0x44, 0x3E))),
        (Role::Data, Some(Color::Rgb(0x4A, 0x7D, 0xFF))),
        (Role::Dim, Some(Color::Indexed(243))),
        (Role::Faint, Some(Color::Indexed(238))),
    ];
    for (role, fg) in expected {
        assert_eq!(color(role), fg, "{role:?}");
    }
    assert_eq!(BG_SELECTION, Color::Rgb(0x26, 0x27, 0x36));
    assert_eq!(BG_BAR, Color::Rgb(0x22, 0x23, 0x30));
    assert_eq!(BG_TAG, Color::Rgb(0x34, 0x1A, 0x22));
    assert_eq!(BG_TAG_DATA, Color::Rgb(0x1A, 0x23, 0x40));
    let colors: Vec<Color> = ROLES.iter().filter_map(|&role| color(role)).collect();
    for (i, a) in colors.iter().enumerate() {
        assert!(colors[i + 1..].iter().all(|b| a != b), "{a:?} repeats");
    }
}

#[test]
fn status_marks_words_and_roles() {
    assert_eq!(status_mark(Status::Fresh), "✓");
    assert_eq!(status_mark(Status::Pending), "◌");
    assert_eq!(status_mark(Status::Stale), "~");
    assert_eq!(status_mark(Status::Broken), "✗");
    assert_eq!(status_words(Status::Fresh), "up to date");
    assert_eq!(status_words(Status::Pending), "not finished");
    assert_eq!(status_words(Status::Stale), "out of date");
    assert_eq!(status_words(Status::Broken), "broken");
    assert_eq!(status_role(Status::Pending), Role::Dim);
    assert_eq!(status_role(Status::Stale), Role::Stale);
}

#[test]
fn theme_from_no_color() {
    assert!(Theme::from_no_color(None).color);
    assert!(Theme::from_no_color(Some(OsStr::new(""))).color);
    assert!(!Theme::from_no_color(Some(OsStr::new("1"))).color);
    assert_eq!(NO_COLOR.style(Role::Term).fg, None);
    assert_eq!(COLOR.style(Role::Term).fg, color(Role::Term));
}

#[test]
fn role_status_colors_marks_and_summary() {
    let system = render(&app(), COLOR, 130, 30);
    assert_role_cell(&system, "~ ", Role::Stale);
    assert_role_cell(&system, "✗ ", Role::Broken);
    assert_role_cell(&system, "● 1 out of date, 1 broken", Role::Broken);
    let alpha = render(&app_at(&TO_ALPHA), COLOR, 100, 30);
    assert_role_cell(&alpha, "~", Role::Stale);
}

#[test]
fn cursor_mark_is_rose() {
    let buffer = render(&app_at(&TO_E1), COLOR, 100, 30);
    assert_role_cell(&buffer, "▌ 1. Walk", Role::Rose);
}

#[test]
fn role_term_colors_only_terms() {
    let buffer = render(&app_at(&TO_E1), COLOR, 100, 30);
    let (tx, ty) = find(&buffer, "ledger entry");
    assert_eq!(buffer[(tx, ty)].fg, Color::Reset);
    assert!(buffer[(tx, ty)].modifier.contains(Modifier::ITALIC));
    let (nx, ny) = find(&buffer, "entry");
    assert!(!buffer[(nx, ny)].modifier.contains(Modifier::ITALIC));
}

#[test]
fn no_color_draw_has_no_color_cells() {
    let mut screens = vec![
        render(&app(), NO_COLOR, 100, 30),
        render(&app_at(&TO_E1), NO_COLOR, 100, 30),
        render(&app_at(&TO_SHARED), NO_COLOR, 100, 30),
    ];
    screens.push(render(&app_at(&[Input::ToggleHelp]), NO_COLOR, 100, 30));
    for buffer in &screens {
        for cell in buffer.content() {
            assert_eq!(cell.fg, Color::Reset);
            assert_eq!(cell.bg, Color::Reset);
        }
    }
    let system = screen(&screens[0]);
    assert!(system.contains('~') && system.contains('✗'));
    let e1 = screen(&screens[1]);
    assert!(e1.contains("`ledger`"));
    assert!(e1.contains("~ Something inside is out of date."));
}

#[test]
fn no_color_underlines_highlighted_or_data_links_and_reverses_cursor_line() {
    let mut app = app_at(&TO_E1);
    app.handle(Input::Down); // step 2 has a link; it is highlighted.
    let buffer = render(&app, NO_COLOR, 100, 30);
    let (x, y) = find(&buffer, "Run the shared part");
    assert!(buffer[(x, y)].modifier.contains(Modifier::UNDERLINED));
    assert!(buffer[(x, y)].modifier.contains(Modifier::BOLD));
    let (x, y) = find(&buffer, "twice.");
    assert!(!buffer[(x, y)].modifier.contains(Modifier::UNDERLINED));
    let (x, y) = find(&buffer, "2. Run");
    assert!(buffer[(x, y)].modifier.contains(Modifier::REVERSED));
    let (x, y) = find(&buffer, "1. Walk");
    assert!(!buffer[(x, y)].modifier.contains(Modifier::REVERSED));
}

#[test]
fn link_renders_as_its_text_only() {
    let spans = inline_spans("Open [the ledger](ops/ledger) now", COLOR);
    let text: String = spans.iter().map(|span| span.content.as_ref()).collect();
    assert_eq!(text, "Open the ledger now");
}

#[test]
fn wide_terminal_centers_main_and_preview() {
    let buffer = render(&app_at(&TO_ALPHA), COLOR, 240, 40);
    let (text_x, text_y) = find(&buffer, "~ Something inside");
    let (panel_x, panel_y) = find(&buffer, "╭");
    let (_, item_y) = find(&buffer, "▌ Sub");
    assert_eq!(text_x, 40);
    assert_eq!(text_y, 7);
    assert_eq!(panel_x, 40 + 84 + 4);
    assert_eq!(panel_y, item_y);
}

#[test]
fn medium_terminal_has_preview_without_offset() {
    let buffer = render(&app_at(&TO_ALPHA), COLOR, 120, 40);
    let (text_x, _) = find(&buffer, "~ Something inside");
    let (panel_x, _) = find(&buffer, "╭");
    assert_eq!(text_x, 3);
    assert_eq!(panel_x, 3 + 67 + 4);
}

#[test]
fn narrow_terminal_has_no_preview() {
    let buffer = render(&app_at(&TO_ALPHA), COLOR, 80, 30);
    let text = screen(&buffer);
    assert!(!text.contains('╭'), "{text}");
    assert!(!text.contains('│'), "{text}");
}

#[test]
fn preview_shows_selected_area() {
    let buffer = render(&app_at(&TO_ALPHA), COLOR, 120, 30);
    let (panel_x, panel_y) = find(&buffer, "╭");
    let (_, bot_y) = find(&buffer, "╰");
    assert!(bot_y > panel_y);
    let preview_top = row_text(&buffer, panel_y);
    assert!(preview_top.contains("Sub"), "{preview_top}");
    assert!(preview_top.contains(" area "), "{preview_top}");
    let (prose_x, _) = find(&buffer, "Inner.");
    assert_eq!(prose_x, panel_x + 2);
}

#[test]
fn preview_shows_linked_step_target() {
    let app = app_at(&[Input::Open, Input::Down, Input::Open, Input::Down]);
    let buffer = render(&app, COLOR, 120, 30);
    let (panel_x, panel_y) = find(&buffer, "╭");
    let preview_top = row_text(&buffer, panel_y);
    assert!(preview_top.contains("Shared part"), "{preview_top}");
    assert!(preview_top.contains(" operation "), "{preview_top}");
    let (sum_x, _) = find(&buffer, "Shared by both flows.");
    assert_eq!(sum_x, panel_x + 2);
    let (step_x, step_y) = find(&buffer, "1. Go on.");
    assert_eq!(step_x, panel_x + 2);
    assert_eq!(Some(buffer[(step_x, step_y)].fg), color(Role::Faint));
    assert_role_cell(&buffer, "Go on.", Role::Dim);
}

#[test]
fn preview_says_unlinked_step_does_not_open() {
    let buffer = render(&app_at(&TO_E1), COLOR, 120, 30);
    assert!(!screen(&buffer).contains('╭'));
}

#[test]
fn preview_steps_wrap_with_hanging_indent() {
    let text = "# Wrap\n\nWraps.\n\n## Only flow\n\nWhen `go()` runs, runs.\n\n1. [Call target](wrap/inner)\n\n## Inner\n\nInside.\n\n1. Do a very long thing in the preview pane that needs several words to say, ending in zebra.\n";
    let mut app = App::new(snapshot_of_area("wrap", text));
    app.handle(Input::Open);
    app.handle(Input::Open);
    let buffer = render(&app, COLOR, 120, 30);
    let (panel_x, _) = find(&buffer, "╭");
    let inner_start = usize::from(panel_x + 2);
    let (_, step_y) = find(&buffer, "1. Do a very");
    let (zebra_x, zebra_y) = find(&buffer, "zebra.");
    assert!(zebra_y > step_y, "{}", screen(&buffer));
    let continuation: String = row_text(&buffer, zebra_y)
        .chars()
        .skip(inner_start)
        .collect();
    assert!(continuation.starts_with("   "), "{continuation:?}");
    assert!(!continuation.starts_with("    "), "{continuation:?}");
    assert_eq!(Some(buffer[(zebra_x, zebra_y)].fg), color(Role::Dim));
}

#[test]
fn document_scrolls_by_line_and_keeps_selected_item_visible() {
    let steps: String = (1..=30).map(|n| format!("{n}. Step {n}.\n")).collect();
    let text = format!("# Long\n\nLong.\n\n## Only flow\n\nWhen `go()` runs, runs.\n\n{steps}");
    let mut app = App::new(snapshot_of_area("long", &text));
    app.handle(Input::Open);
    app.handle(Input::Open);
    let initial = render(&app, COLOR, 100, 25);
    let first_y = find(&initial, "1. Step 1.").1;
    app.handle(Input::ScrollDown);
    let after_j = render(&app, COLOR, 100, 25);
    assert_eq!(find(&after_j, "1. Step 1.").1, first_y - 1);

    for _ in 0..29 {
        app.handle(Input::Down);
    }
    let at_end = render(&app, COLOR, 100, 25);
    assert!(screen(&at_end).contains("▌ 30. Step 30."));
}

#[test]
fn overflow_marks_show_hidden_content() {
    let steps: String = (1..=30).map(|n| format!("{n}. Step {n}.\n")).collect();
    let text = format!("# Long\n\nLong.\n\n## Only flow\n\nWhen `go()` runs, runs.\n\n{steps}");
    let mut app = App::new(snapshot_of_area("long", &text));
    app.handle(Input::Open);
    app.handle(Input::Open);
    let initial = render(&app, COLOR, 100, 20);
    assert!(
        (0..19).any(|y| row_text(&initial, y).contains('↓')),
        "{}",
        screen(&initial)
    );
    assert!(
        (0..19).all(|y| !row_text(&initial, y).contains('↑')),
        "{}",
        screen(&initial)
    );
    app.handle(Input::ScrollDown);
    app.handle(Input::ScrollDown);
    let scrolled = render(&app, COLOR, 100, 20);
    let (up_x, up_y) = find(&scrolled, "↑");
    assert_eq!(up_y, 1);
    assert_eq!(Some(scrolled[(up_x, up_y)].fg), color(Role::Dim));
}

#[test]
fn winbar_drops_backticks_and_uses_page_names() {
    let text = "# Area\n\nArea.\n\n## Entry\n\nWhen `go()` runs, starts.\n\n1. Open the [`ledger`](area/target) now.\n\n## Target\n\nInside.\n\n1. Done.\n";
    let mut app = App::new(snapshot_of_area("area", text));
    app.handle(Input::Open);
    app.handle(Input::Open);
    app.handle(Input::Open);
    let color_buf = render(&app, COLOR, 120, 30);
    let text = screen(&color_buf);
    assert!(text.contains("Shop › Area › Entry"), "{text}");
    assert!(!text.contains('✿'), "{text}");
    assert!(!text.contains('`'), "{text}");
    assert!(!text.contains("from Entry"), "{text}");
}

#[test]
fn overflow_mark_never_covers_text() {
    let tokens = std::iter::repeat_n("abcdefghi", 60)
        .collect::<Vec<_>>()
        .join(" ");
    let text = format!("# Long\n\n{tokens}\n\n## Helper\n\nHelper.\n\n1. Go.\n");
    let mut app = App::new(snapshot_of_area("long", &text));
    app.handle(Input::Open);
    let buffer = render(&app, COLOR, 80, 12);
    let (down_x, down_y) = find(&buffer, "↓");
    assert_eq!(down_x, 79);
    let line_before_mark: String = (0..down_x).map(|x| buffer[(x, down_y)].symbol()).collect();
    assert_eq!(
        line_before_mark,
        "abcdefghi abcdefghi abcdefghi abcdefghi abcdefghi abcdefghi abcdefghi abcdefghi"
    );
}

#[test]
fn control_phrase_is_bold_purple() {
    let md = "# Area\n\nHolds Check.\n\n## Check\n\nWhen called, checks.\n\n1. Read the file.\n2. Whenever the file is missing:\n   1. Report it and stop.\n3. For every [record](data/record):\n   1. Check it.\n";
    let (data, data_problems) =
        read_data(".rosetta/data/d.md", "# Data\n\n## Record\n\nA record.\n");
    assert!(data_problems.is_empty());
    let (system, _) = read_system(".rosetta/system.md", "# Sys\n\nArea.\n");
    let snapshot = Snapshot {
        map: Map {
            system,
            areas: vec![area("area", md)],
            data,
            swarm: None,
            problems: Vec::new(),
        },
        anchors: Anchors::default(),
        report: Report {
            procedures: vec![check("area/check", Status::Fresh)],
            ..Report::default()
        },
        problem_count: 0,
        problems: Vec::new(),
        unmapped: Vec::new(),
        coverage: Coverage::default(),
        survey: None,
    };
    let mut app = App::new(snapshot);
    app.handle(Input::Open);
    app.handle(Input::Open);

    let buffer = render(&app, COLOR, 100, 30);
    let phrase = "Whenever the file is missing:";
    let (px, py) = find(&buffer, phrase);
    for offset in 0..phrase.chars().count() as u16 {
        assert_eq!(buffer[(px + offset, py)].fg, Color::Rgb(0xA7, 0x79, 0xE9));
        assert!(buffer[(px + offset, py)].modifier.contains(Modifier::BOLD));
    }
    assert_eq!(fg_of(&buffer, "Report it and stop"), Color::Reset);
    assert_eq!(fg_of(&buffer, "Read the file"), Color::Reset);

    let (rx, ry) = find(&buffer, "record");
    assert_eq!(Some(buffer[(rx, ry)].fg), color(Role::Data));
    assert!(buffer[(rx, ry)].modifier.contains(Modifier::BOLD));
    let (fx, fy) = find(&buffer, "For every ");
    assert_eq!(buffer[(fx, fy)].fg, Color::Rgb(0xA7, 0x79, 0xE9));
    assert!(buffer[(fx, fy)].modifier.contains(Modifier::BOLD));

    let no_color = render(&app, NO_COLOR, 100, 30);
    let (nc_x, nc_y) = find(&no_color, phrase);
    assert!(no_color[(nc_x, nc_y)].modifier.contains(Modifier::BOLD));
    assert_eq!(no_color[(nc_x, nc_y)].fg, Color::Reset);
}

#[test]
fn data_parts_render_as_parts_line_and_breadcrumbs() {
    let md = "# Area\n\nHolds Lookup.\n\n## Lookup\n\nWhen called, finds a flow.\n\n1. Read the [connection](data/connection).\n";
    let (data, data_problems) = read_data(
        ".rosetta/data/net.md",
        "# Net\n\n## Connection\n\nOne allowed flow.\n\n- [Tuple](data/tuple)\n\n## Tuple\n\nA `5-tuple`.\n",
    );
    assert!(data_problems.is_empty());
    let (system, _) = read_system(".rosetta/system.md", "# Sys\n\nArea.\n");
    let snapshot = Snapshot {
        map: Map {
            system,
            areas: vec![area("area", md)],
            data,
            swarm: None,
            problems: Vec::new(),
        },
        anchors: Anchors::default(),
        report: Report {
            procedures: vec![
                check("data/connection", Status::Fresh),
                check("data/tuple", Status::Fresh),
                check("area/lookup", Status::Fresh),
            ],
            ..Report::default()
        },
        problem_count: 0,
        problems: Vec::new(),
        unmapped: Vec::new(),
        coverage: Coverage::default(),
        survey: None,
    };
    let mut app = App::new(snapshot);
    app.handle(Input::Open); // Area
    app.handle(Input::Open); // Lookup (step 1 links to Connection)

    // Open Connection data screen.
    app.handle(Input::Open);
    let def_buf = render(&app, COLOR, 120, 30);
    let def_screen = screen(&def_buf);
    assert!(def_screen.contains("Connection   data "), "{def_screen}");
    assert!(def_screen.contains("Parts       Tuple"), "{def_screen}");
    assert!(def_screen.contains("Appears in  Lookup"), "{def_screen}");

    // Open the linked part -> breadcrumb uses page name.
    app.handle(Input::Open);
    let linked_buf = render(&app, COLOR, 120, 30);
    let linked_screen = screen(&linked_buf);
    assert!(
        linked_screen.contains("Sys › Area › Lookup › Connection"),
        "{linked_screen}"
    );
    assert!(!linked_screen.contains('✿'), "{linked_screen}");
    assert!(linked_screen.contains("Tuple   data "), "{linked_screen}");
}

#[test]
fn system_screen_leaves_room_left_of_rose() {
    for width in [80_u16, 100, 200] {
        let buffer = render(&app(), COLOR, width, 24);
        let leftmost_rose_x = (0..buffer.area.height)
            .flat_map(|y| {
                row_text(&buffer, y)
                    .chars()
                    .enumerate()
                    .filter(|(_, ch)| ('\u{2800}'..='\u{28FF}').contains(ch))
                    .map(|(x, _)| x as u16)
                    .collect::<Vec<_>>()
            })
            .min()
            .expect("rose braille cells");
        assert!(
            leftmost_rose_x >= 2,
            "width {width}: leftmost rose cell at {leftmost_rose_x}"
        );
    }

    let wide = render(&app(), COLOR, 200, 24);
    let (rose_x, _) = find(&wide, ROSE[0].trim());
    let lead = ROSE[0].chars().take_while(|c| *c == ' ').count() as u16;
    let rose_left = rose_x - lead;
    let (name_x, _) = find(&wide, "Shop");
    assert_eq!(rose_left, (200 - (ROSE_WIDTH as u16 + 4 + 64)) / 2);
    assert_eq!(name_x, rose_left + ROSE_WIDTH as u16 + 4);

    let mut long_snap = snapshot_with(0, Vec::new());
    let (long_sys, _) = read_system(
        ".rosetta/system.md",
        "# Shop\n\nSells many different goods across a wide catalog of items that wraps cleanly.\n",
    );
    long_snap.map.system = long_sys;
    let long_app = App::new(long_snap);
    for width in [80_u16, 100] {
        let buffer = render(&long_app, COLOR, width, 24);
        for y in 0..buffer.area.height - 1 {
            for x in width - 2..width {
                assert_eq!(
                    buffer[(x, y)].symbol(),
                    " ",
                    "width {width} row {y} col {x} not blank:\n{}",
                    screen(&buffer)
                );
            }
        }
    }
}

#[test]
fn system_greeting_renders_rose_and_column_by_terminal_size() {
    // 80x24: rose, four spaces, centered column with map line and areas (no counts).
    let buffer = render(&app(), COLOR, 80, 24);
    let text = screen(&buffer);
    assert!(text.contains(ROSE[0].trim()), "80x24:\n{text}");
    assert!(!text.contains("entry point"), "80x24:\n{text}");
    assert!(text.contains("● 1 out of date, 1 broken"), "80x24:\n{text}");
    assert_eq!(text.matches("Shop").count(), 1, "80x24:\n{text}");
    assert_eq!(text.matches("Zed").count(), 1, "80x24:\n{text}");
    assert!(text.contains("Alpha ~"), "80x24:\n{text}");

    let (rose_x, _) = find(&buffer, ROSE[0].trim());
    let lead = ROSE[0].chars().take_while(|c| *c == ' ').count() as u16;
    let rose_left = rose_x - lead;
    let (name_x, _) = find(&buffer, "Shop");
    assert_eq!(name_x, rose_left + ROSE_WIDTH as u16 + 4);

    let (bar_x, bar_y) = find(&buffer, "▌");
    let (alpha_x, alpha_y) = find(&buffer, "Alpha");
    assert_eq!(bar_y, alpha_y);
    assert_eq!(bar_x, alpha_x - 2);
    assert_eq!(buffer[(bar_x, bar_y)].fg, Color::Rgb(0xE0, 0x07, 0x15));
    assert_eq!(buffer[(alpha_x, alpha_y)].bg, BG_SELECTION);

    // Fresh map: `● map matches the code` in up-to-date color.
    let mut fresh_snap = snapshot_with(0, Vec::new());
    for check in &mut fresh_snap.report.procedures {
        check.status = Status::Fresh;
    }
    let fresh_buf = render(&App::new(fresh_snap), COLOR, 105, 25);
    let fresh_text = screen(&fresh_buf);
    assert!(
        fresh_text.contains("● map matches the code"),
        "{fresh_text}"
    );
    assert_role_cell(&fresh_buf, "● map matches the code", Role::Fresh);

    // 79x24 and 80x19: no braille cell appears, name appears once.
    for (width, height) in [(79, 24), (80, 19)] {
        let small_buf = render(&app(), COLOR, width, height);
        let small = screen(&small_buf);
        assert!(
            !small
                .chars()
                .any(|c| ('\u{2800}'..='\u{28FF}').contains(&c)),
            "{width}x{height}:\n{small}"
        );
        assert_eq!(
            small.matches("Shop").count(),
            1,
            "{width}x{height}:\n{small}"
        );
    }

    // NO_COLOR: no colors or backgrounds, selection is reversed.
    let plain = render(&app(), NO_COLOR, 105, 25);
    for cell in plain.content() {
        assert_eq!(cell.fg, Color::Reset);
        assert_eq!(cell.bg, Color::Reset);
    }
    let (plain_alpha_x, plain_alpha_y) = find(&plain, "Alpha");
    assert!(plain[(plain_alpha_x, plain_alpha_y)]
        .modifier
        .contains(Modifier::REVERSED));

    // Tall system text is cut with `↓` and scrolls with `J`/`K`.
    let words: Vec<String> = (0..150).map(|i| format!("w{i:03}")).collect();
    let long_sys = format!("# Shop\n\n{}\n", words.join(" "));
    let mut long_snap = snapshot_with(0, Vec::new());
    long_snap.map.system = read_system(".rosetta/system.md", &long_sys).0;
    let mut long_app = App::new(long_snap);
    let initial = screen(&render(&long_app, COLOR, 105, 22));
    assert!(initial.contains('↓'), "{initial}");
    assert!(!initial.contains("w149"), "{initial}");
    for _ in 0..20 {
        long_app.handle(Input::ScrollDown);
    }
    let scrolled = screen(&render(&long_app, COLOR, 105, 22));
    assert!(scrolled.contains("w149"), "{scrolled}");
    assert!(scrolled.contains('↑'), "{scrolled}");
}

#[test]
fn link_and_term_roles_follow_color_and_no_color() {
    let link_spans = inline_spans("Open [the ledger](ops/ledger) now", COLOR);
    assert_eq!(link_spans[1].style.fg, Some(Color::Rgb(0xF0, 0x44, 0x3E)));
    assert!(!link_spans[1]
        .style
        .add_modifier
        .contains(Modifier::UNDERLINED));

    let term_spans = inline_spans("Check `ledger` now", COLOR);
    assert_eq!(term_spans[1].style.fg, None);
    assert!(term_spans[1].style.add_modifier.contains(Modifier::ITALIC));

    let no_color_link = inline_spans("Open [the ledger](ops/ledger) now", NO_COLOR);
    assert_eq!(no_color_link[1].style.fg, None);
    assert!(!no_color_link[1]
        .style
        .add_modifier
        .contains(Modifier::UNDERLINED));

    let no_color_term = inline_spans("Check `ledger` now", NO_COLOR);
    assert_eq!(no_color_term[1].style.fg, None);
    assert!(no_color_term[1]
        .style
        .add_modifier
        .contains(Modifier::ITALIC));
}

#[test]
fn step_data_and_operation_links_and_highlight_colors() {
    let md = "# Area\n\nHolds E.\n\n## E\n\nWhen started, runs.\n\n1. Read [the item](data/item) and call [helper](area/helper).\n\n## Helper\n\nHelps.\n";
    let (data, _) = read_data(".rosetta/data/items.md", "# Items\n\n## Item\n\nAn item.\n");
    let (system, _) = read_system(".rosetta/system.md", "# Sys\n\nArea.\n");
    let snapshot = Snapshot {
        map: Map {
            system,
            areas: vec![area("area", md)],
            data,
            swarm: None,
            problems: Vec::new(),
        },
        anchors: Anchors::default(),
        report: Report {
            procedures: vec![
                check("area/e", Status::Fresh),
                check("area/helper", Status::Fresh),
                check("data/item", Status::Fresh),
            ],
            ..Report::default()
        },
        problem_count: 0,
        problems: Vec::new(),
        unmapped: Vec::new(),
        coverage: Coverage::default(),
        survey: None,
    };
    let mut app = App::new(snapshot);
    app.handle(Input::Open); // Area
    app.handle(Input::Open); // E (cursor on step 1, link 0 = data/item)

    let buf1 = render(&app, COLOR, 120, 30);
    // Highlighted link (data/item) has fg = #4A7DFF, bg = BG_SELECTION (no link bg), bold, underlined.
    let (dx, dy) = find(&buf1, "the item");
    assert_eq!(buf1[(dx, dy)].fg, Color::Rgb(0x4A, 0x7D, 0xFF));
    assert_eq!(buf1[(dx, dy)].bg, BG_SELECTION);
    assert!(buf1[(dx, dy)]
        .modifier
        .contains(Modifier::BOLD | Modifier::UNDERLINED));
    // Unhighlighted operation link (helper) has fg = #F0443E, bg = BG_SELECTION, no underline.
    let (ox, oy) = find(&buf1, "helper");
    assert_eq!(buf1[(ox, oy)].fg, Color::Rgb(0xF0, 0x44, 0x3E));
    assert_eq!(buf1[(ox, oy)].bg, BG_SELECTION);
    assert!(!buf1[(ox, oy)].modifier.contains(Modifier::UNDERLINED));

    // Move highlight to second link (`l`).
    app.handle(Input::NextLink);
    let buf2 = render(&app, COLOR, 120, 30);
    let (dx2, dy2) = find(&buf2, "the item");
    assert_eq!(buf2[(dx2, dy2)].fg, Color::Rgb(0x4A, 0x7D, 0xFF));
    assert_eq!(buf2[(dx2, dy2)].bg, BG_SELECTION);
    assert!(!buf2[(dx2, dy2)].modifier.contains(Modifier::UNDERLINED));
    let (ox2, oy2) = find(&buf2, "helper");
    assert_eq!(buf2[(ox2, oy2)].fg, Color::Rgb(0xF0, 0x44, 0x3E));
    assert_eq!(buf2[(ox2, oy2)].bg, BG_SELECTION);
    assert!(buf2[(ox2, oy2)]
        .modifier
        .contains(Modifier::BOLD | Modifier::UNDERLINED));

    // Opening the data link shows a ` data ` kind tag in Role::Data on BG_TAG_DATA.
    app.handle(Input::PrevLink);
    app.handle(Input::Open);
    let data_buf = render(&app, COLOR, 120, 30);
    let (tx, ty) = find(&data_buf, " data ");
    assert_eq!(Some(data_buf[(tx + 1, ty)].fg), color(Role::Data));
    assert_eq!(data_buf[(tx + 1, ty)].bg, BG_TAG_DATA);
}

#[test]
fn preview_follows_highlighted_link_and_wraps_nav_lines() {
    let md = "# Area\n\nHolds E.\n\n## E\n\nWhen started, runs.\n\n1. Read [item](data/item) and call [helper](area/helper).\n2. Do more:\n   1. Nested step.\n   2. Another nested.\n3. Finish.\n\n## Helper\n\nHelps [E](area/e) and [item](data/item).\n\n## AlphaOp\n\nUses [item](data/item).\n\n## BetaOp\n\nUses [item](data/item).\n\n## GammaOp\n\nUses [item](data/item).\n";
    let (data, _) = read_data(
        ".rosetta/data/items.md",
        "# Items\n\n## Item\n\nAn item.\n\n- [Sub](data/sub)\n\n## Sub\n\nSub.\n",
    );
    let (system, _) = read_system(".rosetta/system.md", "# Sys\n\nArea.\n");
    let snapshot = Snapshot {
        map: Map {
            system,
            areas: vec![area("area", md)],
            data,
            swarm: None,
            problems: Vec::new(),
        },
        anchors: Anchors::default(),
        report: Report {
            procedures: vec![
                check("area/e", Status::Fresh),
                check("area/helper", Status::Fresh),
                check("area/alphaop", Status::Fresh),
                check("area/betaop", Status::Fresh),
                check("area/gammaop", Status::Fresh),
                check("data/item", Status::Fresh),
                check("data/sub", Status::Fresh),
            ],
            ..Report::default()
        },
        problem_count: 0,
        problems: Vec::new(),
        unmapped: Vec::new(),
        coverage: Coverage::default(),
        survey: None,
    };
    let mut app = App::new(snapshot);
    app.handle(Input::Open); // Area
    app.handle(Input::Open); // E

    // Preview starts on link 0 (`Item`), whose `Appears in` wraps inside the frame.
    let buf1 = render(&app, COLOR, 105, 25);
    let text1 = screen(&buf1);
    assert!(text1.contains("─ Item ─  data "), "{text1}");
    let (dtx, dty) = find(&buf1, " data ");
    assert_eq!(Some(buf1[(dtx + 1, dty)].fg), color(Role::Data));
    assert_eq!(buf1[(dtx + 1, dty)].bg, BG_TAG_DATA);
    assert!(text1.contains("Parts"), "{text1}");
    assert!(text1.contains("Appears in"), "{text1}");
    // Wrapped continuation of `Appears in` is inside the frame (never cut mid-line).
    assert!(
        text1.contains("│             · GammaOp · Helper"),
        "{text1}"
    );
    // Moving highlight with `l` changes preview title to `Helper`.
    app.handle(Input::NextLink);
    let buf2 = render(&app, COLOR, 105, 25);
    let text2 = screen(&buf2);
    assert!(text2.contains("─ Helper ─  operation "), "{text2}");
    let (otx, oty) = find(&buf2, " operation ");
    assert_eq!(Some(buf2[(otx + 1, oty)].fg), color(Role::Link));
    assert_eq!(buf2[(otx + 1, oty)].bg, BG_TAG);

    // Bottom bar never contains step text or position counts.
    let bar1 = row_text(&buf2, 24);
    assert!(!bar1.contains("Read item"), "{bar1}");
    assert!(!bar1.contains('/'), "{bar1}");

    // Moving onto nested step 2.1 also shows no position count.
    app.handle(Input::Down); // step 2
    app.handle(Input::Down); // step 2.1
    let buf3 = render(&app, COLOR, 105, 25);
    let bar3 = row_text(&buf3, 24);
    assert!(!bar3.contains('/'), "{bar3}");
}

#[test]
fn rose_colors_match_non_space_cells() {
    assert_eq!(ROSE.len(), 18);
    assert_eq!(ROSE_COLORS.len(), 18);
    assert_eq!(ROSE_WIDTH, 40);
    assert_eq!(ROSE[0], "                 ⣀⣤⣶⣶⣿⣿⣿⣷⣶⣦⣤⣀");
    assert_eq!(ROSE[9], "⢀⣼⣿⣿ ⠹⣷⠸⣿⣿⣿⡇⢸⣿⣿ ⣿⣿⣿⣆⠛⠿⠟⢡⣿⣿⡇⢹⣿⣿⠇⣼⣿⣧⠘⣿⣿⣿⣿⡇");
    assert_eq!(ROSE[17], "              ⠈⠉⠉  ⠚⠿⠿⣿⣿⣿⠿⠿⠛⠋⠁");
    for (row, (logo, colors)) in ROSE.iter().zip(ROSE_COLORS.iter()).enumerate() {
        let logo_chars: Vec<char> = logo.chars().collect();
        assert!(logo_chars.len() <= ROSE_WIDTH, "row {row}");
        let mut non_space = 0;
        for (col, &lc) in logo_chars.iter().enumerate() {
            assert!(
                lc == ' ' || ('\u{2801}'..='\u{28FF}').contains(&lc),
                "row {row} col {col}: {lc:?}"
            );
            if lc != ' ' {
                non_space += 1;
            }
        }
        assert_eq!(colors.len(), non_space, "row {row}");
    }
}

#[test]
fn rose_lines_applies_exact_colors_and_pads_width() {
    let colored = rose_lines(COLOR);
    assert_eq!(colored.len(), ROSE.len());
    for (row, line) in colored.iter().enumerate() {
        assert_eq!(line.width(), ROSE_WIDTH, "row {row}");
        let fgs: Vec<Option<Color>> = line
            .spans
            .iter()
            .flat_map(|span| std::iter::repeat_n(span.style.fg, span.content.chars().count()))
            .collect();
        let mut ci = 0;
        for (col, ch) in ROSE[row].chars().enumerate() {
            let expected = if ch == ' ' {
                None
            } else {
                let (r, g, b) = ROSE_COLORS[row][ci];
                ci += 1;
                Some(Color::Rgb(r, g, b))
            };
            assert_eq!(fgs[col], expected, "row {row} col {col}");
        }
        for (col, fg) in fgs.iter().enumerate().skip(ROSE[row].chars().count()) {
            assert_eq!(*fg, None, "row {row} pad col {col}");
        }
    }

    let plain = rose_lines(NO_COLOR);
    for line in plain {
        for span in line.spans {
            assert_eq!(span.style.fg, None);
        }
    }
}

type AnsiCell = (char, Option<(u8, u8, u8)>);

fn parse_ansi_cells(line: &str) -> Vec<AnsiCell> {
    let mut cells = Vec::new();
    let mut current: Option<(u8, u8, u8)> = None;
    let mut rest = line;
    while !rest.is_empty() {
        if let Some(after_esc) = rest.strip_prefix("\x1b[") {
            let end = after_esc.find('m').expect("unterminated SGR escape");
            let code = &after_esc[..end];
            if code == "0" || code.is_empty() {
                current = None;
            } else {
                let parts: Vec<u8> = code.split(';').map(|s| s.parse().unwrap()).collect();
                let rgb = if parts.first() == Some(&1) {
                    &parts[1..]
                } else {
                    &parts[..]
                };
                assert_eq!(rgb[0], 38);
                assert_eq!(rgb[1], 2);
                current = Some((rgb[2], rgb[3], rgb[4]));
            }
            rest = &after_esc[end + 1..];
        } else {
            let ch = rest.chars().next().unwrap();
            let fg = if ch == ' ' { None } else { current };
            cells.push((ch, fg));
            rest = &rest[ch.len_utf8()..];
        }
    }
    while cells.last().is_some_and(|(ch, _)| *ch == ' ') {
        cells.pop();
    }
    cells
}

fn strip_sgr(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(esc) = rest.find("\x1b[") {
        out.push_str(&rest[..esc]);
        let after = &rest[esc + 2..];
        let end = after.find('m').expect("unterminated SGR escape");
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

#[test]
fn start_message_lays_out_side_by_side_and_stacked_by_width() {
    let title = "rosetta 0.1.0";
    let paragraphs = [
        "No .rosetta/ map here.",
        "Run rosetta init to start. It copies the prompt for your mapping agent and shows the map as the agent writes it.",
    ];
    let plain = start_message(title, &paragraphs, 80, false);
    assert!(!plain.contains("\x1b["));
    assert!(plain.ends_with('\n'));
    let rows: Vec<&str> = plain.lines().collect();
    assert_eq!(rows.len(), 18);
    for row in (0..=4).chain(13..=17) {
        assert_eq!(
            rows[row],
            format!("  {}", ROSE[row].trim_end()),
            "row {row}"
        );
    }
    let expected_text = [
        Some("rosetta 0.1.0"),
        None,
        Some("No .rosetta/ map here."),
        None,
        Some("Run rosetta init to start. It"),
        Some("copies the prompt for your"),
        Some("mapping agent and shows the map"),
        Some("as the agent writes it."),
    ];
    for (offset, text) in expected_text.into_iter().enumerate() {
        let row = 5 + offset;
        let bare = format!("  {}", ROSE[row].trim_end());
        match text {
            Some(line) => {
                let pad = " ".repeat(46 - bare.chars().count());
                assert_eq!(rows[row], format!("{bare}{pad}{line}"), "row {row}");
            }
            None => assert_eq!(rows[row], bare, "row {row}"),
        }
    }

    let expected_words: Vec<&str> = std::iter::once(title)
        .chain(paragraphs.iter().copied())
        .flat_map(str::split_whitespace)
        .collect();
    for columns in 20..=200 {
        let rendered = start_message(title, &paragraphs, columns, false);
        assert!(rendered.ends_with('\n'), "columns={columns}");
        for row in rendered.lines() {
            assert!(row.chars().count() < columns, "columns={columns}: {row:?}");
            assert!(!row.ends_with(' '), "columns={columns}: {row:?}");
        }
        let non_rose_words: Vec<&str> = rendered
            .split_whitespace()
            .filter(|word| !word.chars().all(|c| ('\u{2800}'..='\u{28FF}').contains(&c)))
            .collect();
        assert_eq!(non_rose_words, expected_words, "columns={columns}");
    }

    let at_71 = start_message(title, &paragraphs, 71, false);
    assert_eq!(at_71.lines().count(), 18);
    for row in at_71.lines() {
        assert!(row.starts_with("  "), "side-by-side row: {row:?}");
    }
    let at_70 = start_message(title, &paragraphs, 70, false);
    assert!(at_70.lines().count() > 18);
    assert_eq!(at_70.lines().nth(18), Some(""));
    for row in at_70.lines().take(18) {
        assert!(row.starts_with("  "), "stacked row at 70: {row:?}");
    }

    let at_43 = start_message(title, &paragraphs, 43, false);
    assert!(
        at_43
            .chars()
            .any(|c| ('\u{2800}'..='\u{28FF}').contains(&c)),
        "{at_43}"
    );
    for row in at_43.lines().take(18) {
        assert!(row.starts_with("  "), "stacked row at 43: {row:?}");
    }
    let at_42 = start_message(title, &paragraphs, 42, false);
    assert!(
        !at_42
            .chars()
            .any(|c| ('\u{2800}'..='\u{28FF}').contains(&c)),
        "{at_42}"
    );

    let colored = start_message(title, &paragraphs, 80, true);
    assert!(colored.contains("\x1b[1;38;2;224;7;21mrosetta 0.1.0\x1b[0m"));
    assert!(!colored.contains("\x1b[38;5;196m"));
    assert!(!colored.contains("\x1b[38;5;47m"));
    assert_eq!(strip_sgr(&colored), plain);

    const EXPECTED_ROSE_ANS: [&str; 18] = [
        "                 \x1b[38;2;224;7;22m⣀\x1b[38;2;224;7;21m⣤\x1b[38;2;224;7;20m⣶\x1b[38;2;224;7;20m⣶\x1b[38;2;224;7;20m⣿\x1b[38;2;224;7;21m⣿\x1b[38;2;224;7;21m⣿\x1b[38;2;224;7;21m⣷\x1b[38;2;224;7;21m⣶\x1b[38;2;224;7;21m⣦\x1b[38;2;224;7;21m⣤\x1b[38;2;224;7;21m⣀           \x1b[0m",
        "           \x1b[38;2;224;7;22m⢀\x1b[38;2;224;7;20m⣀\x1b[38;2;224;7;22m⣠\x1b[38;2;224;7;22m⣤\x1b[38;2;224;7;21m⣄\x1b[38;2;221;7;20m⣈\x1b[38;2;224;7;22m⠛\x1b[38;2;223;7;20m⢿\x1b[38;2;221;7;19m⠿\x1b[38;2;219;7;20m⠿\x1b[38;2;220;7;20m⠿\x1b[38;2;217;7;19m⣿\x1b[38;2;216;6;20m⣿\x1b[38;2;216;6;19m⣿\x1b[38;2;218;7;19m⣿\x1b[38;2;220;7;20m⣿\x1b[38;2;223;7;20m⣿\x1b[38;2;224;7;21m⣿\x1b[38;2;224;7;20m⣷\x1b[38;2;224;7;21m⣦\x1b[38;2;223;7;19m⡀\x1b[38;2;38;167;79m⢶\x1b[38;2;39;169;80m⣶\x1b[38;2;42;174;83m⣶\x1b[38;2;43;178;85m⣶\x1b[38;2;46;184;88m⣦\x1b[38;2;47;187;90m⡀  \x1b[0m",
        "        \x1b[38;2;224;7;21m⢀\x1b[38;2;224;7;22m⣤\x1b[38;2;224;7;21m⣾\x1b[38;2;224;7;21m⣿\x1b[38;2;221;7;19m⣿\x1b[38;2;218;7;19m⣿\x1b[38;2;216;6;19m⠿\x1b[38;2;216;6;20m⠋\x1b[38;2;218;7;19m⣉\x1b[38;2;222;7;19m⣤\x1b[38;2;221;7;19m⣴\x1b[38;2;221;7;18m⣶\x1b[38;2;220;7;19m⣶\x1b[38;2;220;7;20m⣶\x1b[38;2;220;7;18m⣤\x1b[38;2;220;7;19m⣌\x1b[38;2;209;6;19m⡙\x1b[38;2;202;6;18m⠻\x1b[38;2;205;6;18m⠿\x1b[38;2;209;6;18m⣿\x1b[38;2;211;6;19m⣿\x1b[38;2;216;6;20m⣿\x1b[38;2;220;7;20m⣿\x1b[38;2;224;7;21m⣿\x1b[38;2;223;7;22m⣄\x1b[38;2;36;161;75m⠹\x1b[38;2;35;158;74m⣿\x1b[38;2;38;162;77m⣿\x1b[38;2;42;173;82m⣿\x1b[38;2;44;179;86m⣿  \x1b[0m",
        "       \x1b[38;2;224;7;21m⣴\x1b[38;2;224;7;20m⣿\x1b[38;2;224;7;20m⣿\x1b[38;2;219;7;19m⣿\x1b[38;2;212;6;19m⣿\x1b[38;2;212;6;19m⠟\x1b[38;2;217;7;19m⢁\x1b[38;2;220;7;19m⣴\x1b[38;2;219;7;19m⣿\x1b[38;2;216;6;18m⣿\x1b[38;2;211;6;18m⣿\x1b[38;2;210;6;18m⣿\x1b[38;2;206;6;18m⣿\x1b[38;2;208;6;18m⣿\x1b[38;2;209;6;18m⠿\x1b[38;2;207;6;17m⣿\x1b[38;2;205;6;17m⣿\x1b[38;2;211;6;18m⣿\x1b[38;2;213;6;18m⣦ \x1b[38;2;223;7;19m⣦\x1b[38;2;222;7;19m⣤\x1b[38;2;214;6;19m⣉\x1b[38;2;217;7;20m⠋\x1b[38;2;213;6;19m⢉\x1b[38;2;223;7;21m⣁\x1b[38;2;219;7;20m⣀\x1b[38;2;30;145;67m⠙\x1b[38;2;35;159;75m⠻\x1b[38;2;38;165;78m⣿\x1b[38;2;41;171;82m⣿  \x1b[0m",
        "     \x1b[38;2;224;7;19m⢀\x1b[38;2;224;7;21m⣾\x1b[38;2;224;7;20m⣿\x1b[38;2;222;7;19m⣿\x1b[38;2;213;6;19m⣿\x1b[38;2;206;6;19m⣿\x1b[38;2;200;6;18m⠏\x1b[38;2;222;7;20m⣰\x1b[38;2;216;6;19m⣿\x1b[38;2;209;6;17m⣿\x1b[38;2;200;6;17m⣿\x1b[38;2;195;6;17m⡿\x1b[38;2;198;6;18m⢋\x1b[38;2;211;6;17m⣡\x1b[38;2;212;6;17m⣤\x1b[38;2;213;6;17m⣶\x1b[38;2;211;6;17m⣶\x1b[38;2;214;6;17m⣦\x1b[38;2;212;6;17m⣤\x1b[38;2;204;6;17m⣉\x1b[38;2;201;6;18m⠛\x1b[38;2;194;6;16m⠃\x1b[38;2;205;6;18m⣿\x1b[38;2;209;6;18m⣿\x1b[38;2;216;6;18m⣿\x1b[38;2;220;7;18m⣷\x1b[38;2;222;7;19m⣄\x1b[38;2;209;6;19m⠙\x1b[38;2;212;6;18m⣿\x1b[38;2;217;7;19m⣿\x1b[38;2;221;7;20m⣶\x1b[38;2;224;7;21m⣄\x1b[38;2;41;177;83m⠉  \x1b[0m",
        "     \x1b[38;2;224;7;21m⣾\x1b[38;2;224;7;20m⣿\x1b[38;2;221;7;20m⣿\x1b[38;2;214;6;19m⡿\x1b[38;2;207;6;18m⠋\x1b[38;2;220;7;20m⣠ \x1b[38;2;214;6;18m⣿\x1b[38;2;194;6;17m⣿\x1b[38;2;182;5;16m⣿\x1b[38;2;180;5;17m⠋\x1b[38;2;210;6;17m⣴\x1b[38;2;205;6;16m⣿\x1b[38;2;194;6;15m⣿\x1b[38;2;188;6;15m⣿\x1b[38;2;190;6;15m⠿\x1b[38;2;187;6;16m⠿\x1b[38;2;189;6;16m⠿\x1b[38;2;190;6;15m⣿\x1b[38;2;196;6;15m⣿\x1b[38;2;204;6;15m⣷\x1b[38;2;211;6;17m⡄\x1b[38;2;177;5;17m⢻\x1b[38;2;185;6;16m⣿\x1b[38;2;196;6;17m⣿\x1b[38;2;209;6;18m⣿\x1b[38;2;216;6;18m⣿\x1b[38;2;220;7;19m⣧\x1b[38;2;208;6;20m⡈\x1b[38;2;210;6;19m⢿\x1b[38;2;214;6;18m⣿\x1b[38;2;220;7;20m⣿\x1b[38;2;223;7;21m⣦  \x1b[0m",
        "    \x1b[38;2;224;7;20m⢸\x1b[38;2;224;7;21m⣿\x1b[38;2;222;7;20m⣿\x1b[38;2;216;6;19m⡿\x1b[38;2;212;6;18m⢁\x1b[38;2;221;7;18m⣾\x1b[38;2;218;7;18m⣿\x1b[38;2;203;6;18m⡀\x1b[38;2;197;6;17m⠻\x1b[38;2;180;5;16m⠋\x1b[38;2;197;6;17m⡁\x1b[38;2;193;6;16m⢸\x1b[38;2;185;6;15m⣿\x1b[38;2;168;5;14m⡿\x1b[38;2;173;5;16m⢋\x1b[38;2;201;6;15m⣤\x1b[38;2;194;6;15m⣶\x1b[38;2;189;6;15m⣶\x1b[38;2;193;6;14m⣶\x1b[38;2;200;6;16m⣦\x1b[38;2;187;6;15m⡉\x1b[38;2;176;5;15m⠻\x1b[38;2;188;6;15m⣿ \x1b[38;2;202;6;18m⣌\x1b[38;2;183;5;16m⠻\x1b[38;2;192;6;16m⣿\x1b[38;2;205;6;17m⣿\x1b[38;2;215;6;18m⣿\x1b[38;2;221;7;19m⣧\x1b[38;2;199;6;18m⠸\x1b[38;2;209;6;18m⣿\x1b[38;2;215;6;19m⣿\x1b[38;2;221;7;20m⣿\x1b[38;2;223;7;20m⣧ \x1b[0m",
        "    \x1b[38;2;224;7;21m⢸\x1b[38;2;224;7;20m⣿\x1b[38;2;220;7;20m⣿\x1b[38;2;209;6;19m⠁\x1b[38;2;222;7;19m⣾\x1b[38;2;216;6;18m⣿\x1b[38;2;205;6;17m⣿\x1b[38;2;194;6;17m⣿\x1b[38;2;207;6;16m⢀\x1b[38;2;213;6;17m⣾\x1b[38;2;202;6;16m⣿\x1b[38;2;177;5;14m⣄\x1b[38;2;167;5;15m⠙\x1b[38;2;139;4;14m⠁\x1b[38;2;176;5;14m⣾\x1b[38;2;149;4;14m⣿\x1b[38;2;135;4;13m⣿\x1b[38;2;136;4;13m⠿\x1b[38;2;141;4;13m⢿\x1b[38;2;153;5;13m⣿\x1b[38;2;180;5;14m⣿\x1b[38;2;190;6;14m⡆\x1b[38;2;154;5;14m⢠\x1b[38;2;182;5;15m⣾\x1b[38;2;201;6;17m⣿\x1b[38;2;210;6;17m⣦\x1b[38;2;185;6;16m⠙\x1b[38;2;199;6;17m⠿\x1b[38;2;209;6;18m⣿\x1b[38;2;216;6;18m⣿ \x1b[38;2;199;6;18m⣿\x1b[38;2;209;6;19m⣿\x1b[38;2;217;7;19m⣿\x1b[38;2;222;7;21m⣿\x1b[38;2;220;7;21m⡆\x1b[0m",
        "  \x1b[38;2;41;174;82m⣀\x1b[38;2;38;165;78m⣤\x1b[38;2;223;7;19m⠸\x1b[38;2;223;7;20m⣿\x1b[38;2;221;7;21m⡟\x1b[38;2;218;7;18m⢰\x1b[38;2;221;7;19m⣿\x1b[38;2;214;6;18m⣿\x1b[38;2;200;6;17m⣿\x1b[38;2;185;6;16m⡇\x1b[38;2;214;6;16m⢸\x1b[38;2;205;6;16m⣿\x1b[38;2;187;6;16m⣿\x1b[38;2;167;5;14m⠃\x1b[38;2;198;6;16m⣼\x1b[38;2;172;5;15m⣷\x1b[38;2;126;4;13m⣤\x1b[38;2;114;3;13m⠉\x1b[38;2;180;5;17m⣴\x1b[38;2;162;5;14m⣶\x1b[38;2;172;5;15m⣦\x1b[38;2;119;4;13m⠙\x1b[38;2;145;4;14m⠛\x1b[38;2;180;5;15m⢃\x1b[38;2;144;4;13m⠘\x1b[38;2;165;5;14m⣿\x1b[38;2;187;6;16m⣿\x1b[38;2;209;6;17m⣿\x1b[38;2;205;6;15m⡆\x1b[38;2;196;6;18m⢴\x1b[38;2;200;6;17m⣄\x1b[38;2;216;6;17m⠙\x1b[38;2;181;5;16m⢀\x1b[38;2;195;6;18m⣿\x1b[38;2;205;6;19m⣿\x1b[38;2;215;6;19m⣿\x1b[38;2;221;7;20m⣿\x1b[38;2;220;7;19m⡇\x1b[0m",
        "\x1b[38;2;45;178;86m⢀\x1b[38;2;44;181;86m⣼\x1b[38;2;40;169;80m⣿\x1b[38;2;35;160;74m⣿ \x1b[38;2;223;7;20m⠹\x1b[38;2;218;7;20m⣷\x1b[38;2;219;7;18m⠸\x1b[38;2;221;7;19m⣿\x1b[38;2;213;6;19m⣿\x1b[38;2;199;6;17m⣿\x1b[38;2;183;5;17m⡇\x1b[38;2;215;6;17m⢸\x1b[38;2;203;6;15m⣿\x1b[38;2;184;6;15m⣿ \x1b[38;2;196;6;16m⣿\x1b[38;2;166;5;13m⣿\x1b[38;2;127;4;12m⣿\x1b[38;2;103;3;12m⣆\x1b[38;2;165;5;15m⠛\x1b[38;2;145;4;14m⠿\x1b[38;2;158;5;15m⠟\x1b[38;2;130;4;13m⢡\x1b[38;2;140;4;13m⣿\x1b[38;2;182;5;14m⣿\x1b[38;2;194;6;14m⡇\x1b[38;2;174;5;15m⢹\x1b[38;2;187;6;15m⣿\x1b[38;2;208;6;16m⣿\x1b[38;2;204;6;16m⠇\x1b[38;2;190;6;18m⣼\x1b[38;2;198;6;17m⣿\x1b[38;2;215;6;18m⣧\x1b[38;2;180;5;17m⠘\x1b[38;2;195;6;18m⣿\x1b[38;2;204;6;19m⣿\x1b[38;2;215;6;19m⣿\x1b[38;2;221;7;20m⣿\x1b[38;2;219;7;20m⡇\x1b[0m",
        "\x1b[38;2;46;183;89m⣾\x1b[38;2;43;176;84m⣿\x1b[38;2;39;166;79m⣿\x1b[38;2;35;160;75m⡏\x1b[38;2;221;7;19m⢰\x1b[38;2;223;7;21m⣦\x1b[38;2;215;6;19m⣈ \x1b[38;2;221;7;19m⢿\x1b[38;2;215;6;19m⣿\x1b[38;2;202;6;17m⣿\x1b[38;2;190;6;17m⣷\x1b[38;2;191;6;16m⡈\x1b[38;2;212;6;17m⢿\x1b[38;2;194;6;15m⣿\x1b[38;2;179;5;15m⣧\x1b[38;2;203;6;15m⠙\x1b[38;2;192;6;14m⢿\x1b[38;2;168;5;14m⣿\x1b[38;2;140;4;13m⣿\x1b[38;2;130;4;13m⣷ \x1b[38;2;136;4;13m⣾\x1b[38;2;149;4;14m⣿\x1b[38;2;176;5;14m⣿\x1b[38;2;197;6;15m⡿\x1b[38;2;194;6;15m⠁\x1b[38;2;179;5;15m⠻\x1b[38;2;198;6;16m⣿\x1b[38;2;208;6;16m⡟\x1b[38;2;176;5;16m⢠\x1b[38;2;187;6;17m⣿\x1b[38;2;201;6;17m⣿\x1b[38;2;213;6;19m⣿ \x1b[38;2;197;6;18m⣿\x1b[38;2;207;6;19m⣿\x1b[38;2;216;6;19m⣿\x1b[38;2;221;7;20m⣿\x1b[38;2;219;7;18m⠃\x1b[0m",
        "\x1b[38;2;46;184;89m⠙\x1b[38;2;45;182;87m⣿\x1b[38;2;42;173;82m⣿\x1b[38;2;38;165;78m⡇\x1b[38;2;223;7;20m⢸\x1b[38;2;223;7;20m⣿\x1b[38;2;216;6;19m⣿\x1b[38;2;209;6;19m⣷\x1b[38;2;207;6;19m⡈\x1b[38;2;220;7;19m⢻\x1b[38;2;211;6;19m⣿\x1b[38;2;196;6;17m⣿\x1b[38;2;183;5;16m⣷\x1b[38;2;173;5;17m⣄\x1b[38;2;212;6;17m⠛\x1b[38;2;196;6;15m⠿\x1b[38;2;184;6;15m⣷\x1b[38;2;179;5;15m⡤\x1b[38;2;197;6;17m⠉\x1b[38;2;172;5;15m⣉\x1b[38;2;156;5;13m⣉\x1b[38;2;186;6;16m⠐\x1b[38;2;191;6;14m⠛\x1b[38;2;194;6;15m⠛\x1b[38;2;184;6;16m⣉\x1b[38;2;172;5;15m⣴\x1b[38;2;181;5;16m⣿ \x1b[38;2;194;6;16m⢋\x1b[38;2;173;5;16m⣴\x1b[38;2;183;5;17m⣿\x1b[38;2;196;6;17m⣿\x1b[38;2;208;6;18m⣿\x1b[38;2;216;6;19m⣿ \x1b[38;2;203;6;18m⣿\x1b[38;2;210;6;19m⣿\x1b[38;2;218;7;20m⣿\x1b[38;2;222;7;21m⠏ \x1b[0m",
        "  \x1b[38;2;44;181;86m⠙\x1b[38;2;42;175;83m⠓\x1b[38;2;220;7;17m⠘\x1b[38;2;224;7;21m⣿\x1b[38;2;220;7;20m⣿\x1b[38;2;211;6;19m⣿\x1b[38;2;203;6;19m⣿\x1b[38;2;197;6;17m⣦\x1b[38;2;211;6;19m⡙\x1b[38;2;212;6;19m⠻\x1b[38;2;198;6;17m⠿\x1b[38;2;183;5;16m⠿\x1b[38;2;173;5;16m⠃\x1b[38;2;173;5;17m⣀\x1b[38;2;207;6;16m⠠\x1b[38;2;208;6;17m⣴\x1b[38;2;187;6;16m⣾\x1b[38;2;177;5;15m⣿\x1b[38;2;172;5;14m⣿\x1b[38;2;170;5;15m⣿\x1b[38;2;172;5;16m⣿\x1b[38;2;178;5;15m⣿\x1b[38;2;187;6;16m⣿\x1b[38;2;198;6;16m⣿\x1b[38;2;202;6;16m⠏\x1b[38;2;166;5;16m⣰\x1b[38;2;173;5;16m⣿\x1b[38;2;185;6;16m⣿\x1b[38;2;198;6;18m⣿\x1b[38;2;208;6;18m⣿\x1b[38;2;216;6;18m⣿\x1b[38;2;213;6;19m⠃\x1b[38;2;209;6;19m⡄\x1b[38;2;214;6;19m⢸\x1b[38;2;218;7;20m⡿\x1b[38;2;220;7;20m⠋\x1b[38;2;38;168;78m⣰\x1b[38;2;38;164;77m⡀\x1b[0m",
        "     \x1b[38;2;224;7;21m⠹\x1b[38;2;224;7;20m⣿\x1b[38;2;220;7;19m⣿\x1b[38;2;212;6;18m⣿\x1b[38;2;202;6;18m⣿\x1b[38;2;196;6;18m⣿\x1b[38;2;187;6;17m⡀\x1b[38;2;218;7;19m⢶\x1b[38;2;214;6;18m⣶\x1b[38;2;203;6;17m⣾\x1b[38;2;191;6;17m⣿\x1b[38;2;187;6;17m⣦\x1b[38;2;194;6;17m⣌\x1b[38;2;211;6;18m⠛\x1b[38;2;209;6;17m⠿\x1b[38;2;202;6;16m⠿\x1b[38;2;202;6;16m⠿\x1b[38;2;203;6;15m⠿\x1b[38;2;207;6;16m⠟\x1b[38;2;205;6;15m⢋\x1b[38;2;193;6;17m⣁\x1b[38;2;170;5;16m⠘\x1b[38;2;191;6;17m⣿\x1b[38;2;196;6;17m⣿\x1b[38;2;204;6;17m⣿\x1b[38;2;211;6;18m⣿\x1b[38;2;216;6;19m⡿\x1b[38;2;210;6;18m⢁\x1b[38;2;209;6;19m⣼\x1b[38;2;222;7;21m⡇\x1b[38;2;29;137;63m⢀\x1b[38;2;28;141;65m⣤\x1b[38;2;34;156;73m⣾\x1b[38;2;38;162;76m⣿\x1b[38;2;41;173;82m⣧\x1b[0m",
        "      \x1b[38;2;224;7;22m⠙\x1b[38;2;224;7;20m⣿\x1b[38;2;221;7;20m⣿\x1b[38;2;215;6;19m⣿\x1b[38;2;207;6;19m⣿\x1b[38;2;202;6;19m⣷\x1b[38;2;202;6;19m⣄\x1b[38;2;220;7;19m⠙\x1b[38;2;216;6;18m⢿\x1b[38;2;212;6;19m⣿\x1b[38;2;207;6;18m⣿\x1b[38;2;202;6;17m⣿\x1b[38;2;199;6;17m⣿\x1b[38;2;199;6;17m⣷\x1b[38;2;195;6;17m⣶\x1b[38;2;195;6;18m⣶\x1b[38;2;195;6;17m⣶\x1b[38;2;198;6;18m⣿\x1b[38;2;201;6;18m⣿\x1b[38;2;200;6;17m⠋\x1b[38;2;211;6;18m⣸\x1b[38;2;212;6;18m⣿\x1b[38;2;213;6;19m⠿\x1b[38;2;217;7;18m⠟\x1b[38;2;214;6;19m⢉\x1b[38;2;210;6;19m⣴\x1b[38;2;212;6;19m⣿\x1b[38;2;217;7;20m⣿\x1b[38;2;213;6;18m⠃\x1b[38;2;32;151;70m⣼\x1b[38;2;34;154;72m⣿\x1b[38;2;37;160;75m⣿\x1b[38;2;40;170;81m⣿\x1b[38;2;42;176;84m⡿\x1b[0m",
        "       \x1b[38;2;223;7;21m⠈\x1b[38;2;224;7;22m⠻\x1b[38;2;222;7;21m⣿\x1b[38;2;219;7;19m⣿\x1b[38;2;215;6;19m⣿\x1b[38;2;209;6;19m⣿\x1b[38;2;205;6;19m⣷\x1b[38;2;207;6;19m⣤\x1b[38;2;210;6;18m⣉\x1b[38;2;220;7;18m⠛\x1b[38;2;218;7;17m⠻\x1b[38;2;216;6;18m⠿\x1b[38;2;212;6;19m⠿\x1b[38;2;212;6;18m⠿\x1b[38;2;215;6;18m⠿\x1b[38;2;215;6;18m⠛\x1b[38;2;213;6;19m⢋\x1b[38;2;192;6;18m⣠\x1b[38;2;194;6;18m⣤\x1b[38;2;198;6;18m⣤\x1b[38;2;200;6;19m⣤\x1b[38;2;206;6;19m⣶\x1b[38;2;209;6;18m⣾\x1b[38;2;211;6;19m⣿\x1b[38;2;215;6;19m⣿\x1b[38;2;219;7;19m⡿\x1b[38;2;217;7;20m⠃\x1b[38;2;35;158;74m⠸\x1b[38;2;36;163;76m⠿\x1b[38;2;38;169;79m⠟\x1b[38;2;41;172;82m⠛\x1b[38;2;43;182;86m⠉ \x1b[0m",
        "         \x1b[38;2;223;7;19m⠈\x1b[38;2;224;7;21m⠙\x1b[38;2;222;7;21m⠻\x1b[38;2;220;7;21m⢿\x1b[38;2;218;7;20m⣿\x1b[38;2;215;6;20m⣿\x1b[38;2;213;6;19m⣿\x1b[38;2;211;6;19m⣿\x1b[38;2;210;6;18m⣷\x1b[38;2;208;6;19m⡶\x1b[38;2;194;6;17m⠂\x1b[38;2;210;6;18m⣰\x1b[38;2;205;6;18m⣶\x1b[38;2;203;6;19m⣿\x1b[38;2;203;6;19m⣿\x1b[38;2;203;6;19m⣿\x1b[38;2;205;6;19m⣿\x1b[38;2;209;6;19m⣿\x1b[38;2;211;6;19m⣿\x1b[38;2;214;6;19m⣿\x1b[38;2;217;7;19m⣿\x1b[38;2;219;7;20m⠿\x1b[38;2;222;7;21m⠋        \x1b[0m",
        "              \x1b[38;2;219;7;18m⠈\x1b[38;2;219;7;19m⠉\x1b[38;2;219;7;21m⠉  \x1b[38;2;221;7;21m⠚\x1b[38;2;220;7;20m⠿\x1b[38;2;217;7;19m⠿\x1b[38;2;218;7;20m⣿\x1b[38;2;218;7;19m⣿\x1b[38;2;218;7;20m⣿\x1b[38;2;218;7;19m⠿\x1b[38;2;220;7;19m⠿\x1b[38;2;221;7;20m⠛\x1b[38;2;222;7;21m⠋\x1b[38;2;221;7;20m⠁          \x1b[0m",
    ];
    for (row, (got_row, exp_row)) in colored.lines().zip(EXPECTED_ROSE_ANS.iter()).enumerate() {
        let mut got_cells = parse_ansi_cells(got_row.strip_prefix("  ").unwrap());
        got_cells.truncate(ROSE[row].chars().count());
        while got_cells.last().is_some_and(|(ch, _)| *ch == ' ') {
            got_cells.pop();
        }
        assert_eq!(got_cells, parse_ansi_cells(exp_row), "row {row}");
    }
}

#[test]
fn finder_overlay_renders_frame_query_results_and_preview_at_105x25() {
    let mut app = app_at(&TO_E1);
    app.handle(Input::StartSearch);
    app.handle(Input::Char('p'));
    app.handle(Input::Char('a'));
    app.handle(Input::Char('r'));
    app.handle(Input::Char('t'));

    let buffer = render(&app, COLOR, 105, 25);
    let text = screen(&buffer);
    assert!(text.contains(" find "), "{text}");
    assert!(text.contains("› part▏"), "{text}");
    assert!(text.contains("Shared part"), "{text}");
    assert!(text.contains("operation"), "{text}");
    assert!(text.contains("E1 flow"), "{text}");
    assert!(text.contains("│"), "{text}");
    assert!(text.contains("▌"), "{text}");
    for y in 0..24 {
        assert_eq!(buffer[(0, y)].symbol(), " ", "left margin at row {y}");
        assert_eq!(buffer[(104, y)].symbol(), " ", "right margin at row {y}");
    }

    let (fx, fy) = find(&buffer, " find ");
    assert_eq!(Some(buffer[(fx + 1, fy)].fg), color(Role::Rose));
    let (mx, my) = find(&buffer, "▌");
    assert_eq!(Some(buffer[(mx, my)].fg), color(Role::Rose));
    assert_eq!(buffer[(mx, my)].bg, BG_SELECTION);

    // Under NO_COLOR, selection is reversed and no color cells exist.
    let plain = render(&app, NO_COLOR, 105, 25);
    let (px, py) = find(&plain, "▌");
    assert!(plain[(px, py)].modifier.contains(Modifier::REVERSED));
    for y in 0..25 {
        for x in 0..105 {
            assert_eq!(plain[(x, y)].fg, Color::Reset);
            assert_eq!(plain[(x, y)].bg, Color::Reset);
        }
    }
}

#[test]
fn finder_tree_renders_indent_and_expand_marks_and_wraps_preview_path() {
    let mut app = app_at(&[Input::Open]);
    app.handle(Input::StartSearch);
    app.handle(Input::Char('.'));
    let collapsed_buf = render(&app, COLOR, 105, 25);
    let collapsed = screen(&collapsed_buf);
    assert!(collapsed.contains("▸ Sub"), "{collapsed}");
    assert!(collapsed.contains("▸ E1 flow"), "{collapsed}");
    let (sx, sy) = find(&collapsed_buf, "Sub");
    assert_eq!(collapsed_buf[(sx, sy)].fg, Color::Reset);
    assert!(collapsed_buf[(sx, sy)].modifier.contains(Modifier::BOLD));

    // Normal mode -> down to E1 flow -> expand with l
    app.handle(Input::Cancel);
    app.handle(Input::Down);
    app.handle(Input::NextLink);
    let expanded = render(&app, COLOR, 105, 25);
    let expanded_text = screen(&expanded);
    assert!(expanded_text.contains("▾ E1 flow"), "{expanded_text}");
    assert!(expanded_text.contains("    Shared part"), "{expanded_text}");
    assert!(expanded_text.contains("    Quota check"), "{expanded_text}");
    assert!(!expanded_text.contains('├'), "{expanded_text}");
    assert!(!expanded_text.contains('└'), "{expanded_text}");

    let (mx, my) = find(&expanded, "▾");
    assert_eq!(Some(expanded[(mx, my)].fg), color(Role::Dim));

    // Preview path wraps rather than truncating with `…` on narrow preview.
    app.handle(Input::Down);
    let previewed = screen(&render(&app, COLOR, 80, 25));
    assert!(!previewed.contains('…'), "{previewed}");
}

fn summary_data_link_app() -> App {
    let text = "# Store\n\nStore holds Checkout.\n\n## Checkout\n\nWhen [the cart](data/cart) is ready, submit.\n\n1. [Charge](store/charge).\n\n## Charge\n\nBills the card.\n";
    let (data, data_problems) = read_data(
        ".rosetta/data/store.md",
        "# Store\n\n## Cart\n\nA shopping cart.\n",
    );
    assert!(data_problems.is_empty());
    let mut snapshot = snapshot_of_area("store", text);
    snapshot.map.data = data;
    App::new(snapshot)
}

#[test]
fn finder_preview_colors_data_links_in_summary() {
    let mut app = summary_data_link_app();
    app.handle(Input::StartSearch);
    for ch in "checkout".chars() {
        app.handle(Input::Char(ch));
    }

    let buffer = render(&app, COLOR, 105, 25);
    let (dx, dy) = find(&buffer, "the cart");
    assert_eq!(Some(buffer[(dx, dy)].fg), color(Role::Data));
}

#[test]
fn summary_with_links_aligns_with_page_name() {
    let mut app = summary_data_link_app();
    app.handle(Input::Open);
    app.handle(Input::Open);

    let buffer = render(&app, COLOR, 105, 25);
    let (crumb_x, _) = find(&buffer, "Shop ›");
    let (name_x, _) = find(&buffer, "Checkout");
    let (summary_x, summary_y) = find(&buffer, "When the cart");
    let (step_x, _) = find(&buffer, "1. Charge");
    assert_eq!(name_x, crumb_x);
    assert_eq!(summary_x, crumb_x);
    assert_eq!(step_x, summary_x + 2);
    let (bar_x, bar_y) = find(&buffer, "▌");
    assert_eq!(bar_y, summary_y);
    assert_eq!(bar_x, summary_x - 2);
}

#[test]
fn waiting_map_renders_waiting_screen_at_wide_and_narrow_sizes() {
    let dir = tempfile::TempDir::new().unwrap();
    rosetta::setup::init(dir.path()).unwrap();
    let mut app = App::new(rosetta::tui::load::load(dir.path()).unwrap());

    for (w, h) in [(120, 30), (60, 20)] {
        let buffer = render(&app, COLOR, w, h);
        let text = screen(&buffer);
        assert!(
            text.contains("Waiting for your mapping agent"),
            "{w}x{h}:\n{text}"
        );
        assert!(
            text.contains("Press u to copy the prompt for your mapping agent."),
            "{w}x{h}:\n{text}"
        );
        assert!(
            !text.contains("Paste this into your mapping agent:"),
            "{w}x{h}:\n{text}"
        );
        assert!(!text.contains(MAP_PROMPT), "{w}x{h}:\n{text}");
        assert!(
            text.contains("This screen follows the agent as it writes the map."),
            "{w}x{h}:\n{text}"
        );
        assert!(!text.contains("<System name>"), "{w}x{h}:\n{text}");
        assert!(!text.contains("map matches the code"), "{w}x{h}:\n{text}");
        assert!(!text.contains("matches the code"), "{w}x{h}:\n{text}");
        let bar = row_text(&buffer, h - 1);
        assert!(
            bar.contains("● waiting for your agent"),
            "{w}x{h} bar: {bar}"
        );
    }

    app.copied(MAP_PROMPT, Paste::Agent, true);
    for (w, h) in [(120, 30), (60, 20)] {
        let buffer = render(&app, COLOR, w, h);
        let text = screen(&buffer);
        assert!(
            text.contains("Waiting for your mapping agent"),
            "{w}x{h}:\n{text}"
        );
        assert!(
            text.contains("Paste the copied prompt into your mapping agent."),
            "{w}x{h}:\n{text}"
        );
        assert!(
            !text.contains("Paste this into your mapping agent:"),
            "{w}x{h}:\n{text}"
        );
        assert!(!text.contains("Press u to copy"), "{w}x{h}:\n{text}");
        assert!(!text.contains(MAP_PROMPT), "{w}x{h}:\n{text}");
        assert!(
            text.contains("This screen follows the agent as it writes the map."),
            "{w}x{h}:\n{text}"
        );
    }
}

#[test]
fn active_agent_bar_shows_spinner_and_coverage_and_resets_when_inactive() {
    let dir = tempfile::TempDir::new().unwrap();
    rosetta::setup::init(dir.path()).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/a.rs"), "a".repeat(300)).unwrap();
    std::fs::write(dir.path().join("src/b.rs"), "b".repeat(700)).unwrap();
    let sha = rosetta::anchor::hash_span(
        dir.path(),
        "src/a.rs",
        rosetta::anchor::LineSpan::new(1, 1).unwrap(),
    )
    .unwrap();
    std::fs::write(
        dir.path().join(".rosetta/anchors.json"),
        format!(
            r#"{{"version":5,"procedures":{{"ops/start":{{"sources":[{{"path":"src/a.rs","start_line":1,"end_line":1,"sha256":"{sha}"}}]}}}}}}"#
        ),
    )
    .unwrap();
    let mut app = App::new(rosetta::tui::load::load(dir.path()).unwrap());

    std::fs::write(
        dir.path().join(".rosetta/areas/ops.md"),
        "# Ops\n\nOps.\n\n## Start\n\nWhen started, runs.\n\n1. [Next](ops/next).\n\n## Next\n\nRuns next.\n",
    )
    .unwrap();
    let t0 = std::time::Instant::now();
    app.reload(rosetta::tui::load::load(dir.path()).unwrap(), t0);

    let buffer = render(&app, COLOR, 120, 30);
    let bar = row_text(&buffer, 29);
    assert!(
        bar.contains("⠋ your agent is writing the map") && !bar.contains('%'),
        "{bar}"
    );
    let sx = bar.chars().take_while(|&c| c != '⠋').count() as u16;
    assert_eq!(Some(buffer[(sx, 29)].fg), color(Role::Rose));
    let (tx, ty) = find(&buffer, "your agent is writing the map");
    assert_eq!(Some(buffer[(tx, ty)].fg), color(Role::Dim));

    app.tick(t0 + std::time::Duration::from_millis(100));
    let bar = row_text(&render(&app, COLOR, 120, 30), 29);
    assert!(
        bar.contains("⠙ your agent is writing the map") && !bar.contains('%'),
        "{bar}"
    );

    app.tick(t0 + std::time::Duration::from_secs(11));
    let bar = row_text(&render(&app, COLOR, 120, 30), 29);
    assert!(bar.contains("● waiting for your agent"), "{bar}");
}

#[test]
fn active_agent_bar_omits_percentage_when_no_code_files() {
    let dir = tempfile::TempDir::new().unwrap();
    rosetta::setup::init(dir.path()).unwrap();
    let mut app = App::new(rosetta::tui::load::load(dir.path()).unwrap());

    std::fs::write(dir.path().join(".rosetta/areas/ops.md"), "# Ops\n\nOps.\n").unwrap();
    let t0 = std::time::Instant::now();
    app.reload(rosetta::tui::load::load(dir.path()).unwrap(), t0);

    let bar = row_text(&render(&app, COLOR, 120, 30), 29);
    assert!(
        bar.contains("⠋ your agent is writing the map") && !bar.contains("·"),
        "{bar}"
    );
}

#[test]
fn waiting_map_with_pages_shows_progress_screen() {
    let dir = tempfile::TempDir::new().unwrap();
    rosetta::setup::init(dir.path()).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/a.rs"), "a".repeat(300)).unwrap();
    std::fs::write(dir.path().join("src/b.rs"), "b".repeat(700)).unwrap();
    let sha = rosetta::anchor::hash_span(
        dir.path(),
        "src/a.rs",
        rosetta::anchor::LineSpan::new(1, 1).unwrap(),
    )
    .unwrap();
    std::fs::write(
        dir.path().join(".rosetta/anchors.json"),
        format!(
            r#"{{"version":5,"procedures":{{"ops/start":{{"sources":[{{"path":"src/a.rs","start_line":1,"end_line":1,"sha256":"{sha}"}}]}}}}}}"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.path().join(".rosetta/areas/ops.md"),
        "# Ops\n\nOps.\n\n## Start\n\nWhen started, runs.\n",
    )
    .unwrap();
    let mut app = App::new(rosetta::tui::load::load(dir.path()).unwrap());
    app.resume_writing(Duration::from_secs(5), Instant::now());

    let text = screen(&render(&app, COLOR, 120, 30));
    assert!(
        text.contains("Your mapping agent is writing the map"),
        "{text}"
    );
    assert!(text.contains("30% of the code mapped so far."), "{text}");
    assert!(
        text.contains("The map shows here once the agent describes the system."),
        "{text}"
    );
    assert!(!text.contains("Press u"), "{text}");
    assert!(!text.contains("Waiting for your mapping agent"), "{text}");

    let dir_empty = tempfile::TempDir::new().unwrap();
    rosetta::setup::init(dir_empty.path()).unwrap();
    std::fs::write(
        dir_empty.path().join(".rosetta/areas/ops.md"),
        "# Ops\n\nOps.\n",
    )
    .unwrap();
    let mut app_empty = App::new(rosetta::tui::load::load(dir_empty.path()).unwrap());
    app_empty.resume_writing(Duration::from_secs(30), Instant::now());
    let text_empty = screen(&render(&app_empty, COLOR, 120, 30));
    assert!(
        text_empty.contains("Your mapping agent is writing the map"),
        "{text_empty}"
    );
    assert!(!text_empty.contains("mapped so far."), "{text_empty}");
    assert!(
        text_empty.contains("The map shows here once the agent describes the system."),
        "{text_empty}"
    );
}

#[test]
fn failing_to_passing_reload_shows_ready_and_matches_without_spinner() {
    let dir = tempfile::TempDir::new().unwrap();
    rosetta::setup::init(dir.path()).unwrap();
    let mut app = App::new(rosetta::tui::load::load(dir.path()).unwrap());

    std::fs::write(
        dir.path().join(".rosetta/system.md"),
        "# Shop\n\nSells things. Open Ops first.\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join(".rosetta/areas/ops.md"),
        "# Ops\n\nOps holds Start.\n\n## Start\n\nWhen started, runs it.\n\n1. Go.\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/fresh.rs"), "a\nb\nc\n").unwrap();
    let sha = rosetta::anchor::hash_span(
        dir.path(),
        "src/fresh.rs",
        rosetta::anchor::LineSpan::new(1, 2).unwrap(),
    )
    .unwrap();
    std::fs::write(
        dir.path().join(".rosetta/anchors.json"),
        format!(
            r#"{{"version":5,"procedures":{{"ops/start":{{"sources":[{{"path":"src/fresh.rs","start_line":1,"end_line":2,"sha256":"{sha}"}}]}}}}}}"#
        ),
    )
    .unwrap();

    let t0 = std::time::Instant::now();
    app.reload(rosetta::tui::load::load(dir.path()).unwrap(), t0);

    assert!(!app.agent_active(t0));
    let bar = row_text(&render(&app, COLOR, 120, 30), 29);
    assert!(bar.contains("the map is ready"), "{bar}");
    assert!(bar.contains("● matches the code"), "{bar}");
    assert!(!bar.contains("your agent is writing the map"), "{bar}");
    assert!(!bar.contains('⠋'), "{bar}");
}

#[test]
fn pending_unanchored_pages_show_being_written_and_never_broken_or_press_u() {
    let (system, _) = read_system(".rosetta/system.md", "# Shop\n\nSells things.\n");
    let mut app = App::new(Snapshot {
        map: Map {
            system,
            areas: vec![area(
                "ops",
                "# Ops\n\nOps.\n\n## Start\n\nWhen started, runs.\n\n1. [Next](ops/next).\n\n## Next\n\nRuns next.\n\n1. Finish.\n",
            )],
            data: Vec::new(),
            swarm: None,
            problems: Vec::new(),
        },
        anchors: Anchors::default(),
        report: Report {
            procedures: vec![check("ops/start", Status::Fresh)],
            unanchored: vec!["ops/next".to_string()],
            ..Report::default()
        },
        problem_count: 0,
        problems: Vec::new(),
        unmapped: Vec::new(),
        coverage: Coverage {
            covered: 42,
            total: 100,
        },
        survey: None,
    });

    let sys_buf = render(&app, COLOR, 120, 30);
    let sys_text = screen(&sys_buf);
    assert!(sys_text.contains("● the map is not finished"), "{sys_text}");
    assert!(sys_text.contains("Ops  not finished"), "{sys_text}");
    assert!(
        sys_text.contains("The map is not finished. Press u to copy the prompt"),
        "{sys_text}"
    );
    assert!(!sys_text.to_lowercase().contains("broken"), "{sys_text}");
    assert!(!sys_text.contains('✗'), "{sys_text}");
    let (mx, my) = find(&sys_buf, "● the map is not finished");
    assert_eq!(Some(sys_buf[(mx, my)].fg), color(Role::Dim));

    // Open Ops area (pending only inside)
    assert_eq!(app.handle(Input::Open), Action::Continue);
    let area_buf = render(&app, COLOR, 120, 30);
    let area_text = screen(&area_buf);
    assert!(area_text.contains("Start ◌"), "{area_text}");
    assert!(area_text.contains("Next ◌"), "{area_text}");
    assert!(
        area_text.contains("◌ something inside is not finished"),
        "{area_text}"
    );
    assert!(!area_text.contains("Not finished:"), "{area_text}");
    assert!(!area_text.to_lowercase().contains("broken"), "{area_text}");
    assert!(!area_text.contains('✗'), "{area_text}");
    assert!(!area_text.contains("Press u"), "{area_text}");
    let (bx, by) = find(&area_buf, "◌ something inside is not finished");
    assert_eq!(Some(area_buf[(bx, by)].fg), color(Role::Dim));

    // Open Start (fresh own, pending inside)
    assert_eq!(app.handle(Input::Open), Action::Continue);
    let start_buf = render(&app, COLOR, 120, 30);
    let start_text = screen(&start_buf);
    assert!(start_text.contains("Next ◌"), "{start_text}");
    assert!(
        start_text.contains("◌ something inside is not finished"),
        "{start_text}"
    );
    assert!(
        !screen(&render(&app, COLOR, 60, 20)).contains("Not finished:"),
        "{start_text}"
    );
    assert!(
        !start_text.to_lowercase().contains("broken"),
        "{start_text}"
    );
    assert!(!start_text.contains("Press u"), "{start_text}");

    // Open Next (own pending)
    assert_eq!(app.handle(Input::Open), Action::Continue);
    let next_buf = render(&app, COLOR, 120, 30);
    let next_text = screen(&next_buf);
    assert!(
        next_text.contains("◌ Not finished: not yet tied to the code."),
        "{next_text}"
    );
    assert!(next_text.contains("◌ page is not finished"), "{next_text}");
    assert!(!next_text.to_lowercase().contains("broken"), "{next_text}");
    assert!(!next_text.contains('✗'), "{next_text}");
    assert!(!next_text.contains("Press u"), "{next_text}");
    let (px, py) = find(&next_buf, "◌ Not finished: not yet tied to the code.");
    assert_eq!(Some(next_buf[(px, py)].fg), color(Role::Dim));
    let (pbx, pby) = find(&next_buf, "◌ page is not finished");
    assert_eq!(Some(next_buf[(pbx, pby)].fg), color(Role::Dim));
}

#[test]
fn system_counts_ignore_pending_when_stale_or_broken_present() {
    let (system, _) = read_system(".rosetta/system.md", "# Shop\n\nSells things.\n");
    let app = App::new(Snapshot {
        map: Map {
            system,
            areas: vec![area(
                "ops",
                "# Ops\n\nOps.\n\n## Start\n\nWhen started, runs.\n\n1. Go.\n\n## Next\n\nRuns next.\n\n1. Finish.\n",
            )],
            data: Vec::new(),
            swarm: None,
            problems: Vec::new(),
        },
        anchors: Anchors::default(),
        report: Report {
            procedures: vec![check("ops/start", Status::Stale)],
            unanchored: vec!["ops/next".to_string()],
            ..Report::default()
        },
        problem_count: 0,
        problems: Vec::new(),
        unmapped: Vec::new(),
        coverage: Coverage::default(),
        survey: None,
    });
    let text = screen(&render(&app, COLOR, 120, 30));
    assert!(text.contains("● 1 out of date"), "{text}");
    assert!(!text.contains("broken"), "{text}");
    assert!(!text.contains("being written"), "{text}");
}

#[test]
fn bottom_bar_omits_position_on_system_area_and_procedure() {
    let md = "# Area\n\nHolds Ops.\n\n## Ops\n\nWhen started, uses [Helper](area/helper) for work.\n\n1. Step one.\n2. Step two.\n3. Step three:\n   1. Nested a.\n   2. Nested b.\n4. Step four.\n\n## Helper\n\nWhen called, runs [Ops](area/ops).\n\n## Third\n\nWhen triggered, third.\n";
    let (system, _) = read_system(".rosetta/system.md", "# Sys\n\nArea.\n");
    let mut app = App::new(Snapshot {
        map: Map {
            system,
            areas: vec![area("area", md)],
            data: Vec::new(),
            swarm: None,
            problems: Vec::new(),
        },
        anchors: Anchors::default(),
        report: Report {
            procedures: vec![
                check("area/ops", Status::Fresh),
                check("area/helper", Status::Fresh),
                check("area/third", Status::Fresh),
            ],
            ..Report::default()
        },
        problem_count: 0,
        problems: Vec::new(),
        unmapped: Vec::new(),
        coverage: Coverage::default(),
        survey: None,
    });

    // System screen.
    let sys_bar = row_text(&render(&app, COLOR, 105, 25), 24);
    assert!(!sys_bar.contains('/'), "{sys_bar}");

    // Area screen across all children.
    app.handle(Input::Open);
    for _ in 0..3 {
        let bar = row_text(&render(&app, COLOR, 105, 25), 24);
        assert!(!bar.contains('/'), "{bar}");
        app.handle(Input::Down);
    }

    // Procedure screen across summary, top-level step, nested step, and nav.
    app.handle(Input::Up);
    app.handle(Input::Up);
    app.handle(Input::Open);
    for _ in 0..8 {
        let bar = row_text(&render(&app, COLOR, 105, 25), 24);
        assert!(!bar.contains('/'), "{bar}");
        app.handle(Input::Down);
    }
}

#[test]
fn drift_filter_hides_unlinked_steps_keeps_summary_and_shows_empty_message() {
    let md = "# Area\n\nHolds Ops.\n\n## Ops\n\nWhen started, uses [Fresh Op](area/fresh-op) for work.\n\n1. Unlinked step.\n2. Calls [Fresh Op](area/fresh-op).\n3. Calls [Stale Op](area/stale-op).\n\n## Fresh Op\n\nWhen started, runs fresh.\n\n1. Unlinked fresh step.\n2. Calls [Leaf](area/leaf).\n\n## Stale Op\n\nWhen started, runs stale.\n\n## Leaf\n\nLeaf.\n";
    let (system, _) = read_system(".rosetta/system.md", "# Sys\n\nArea.\n");
    let make_app = |stale_op_status: Status| {
        App::new(Snapshot {
            map: Map {
                system: system.clone(),
                areas: vec![area("area", md)],
                data: Vec::new(),
                swarm: None,
                problems: Vec::new(),
            },
            anchors: Anchors::default(),
            report: Report {
                procedures: vec![
                    check("area/ops", Status::Fresh),
                    check("area/fresh-op", Status::Fresh),
                    check("area/stale-op", stale_op_status),
                    check("area/leaf", Status::Fresh),
                ],
                ..Report::default()
            },
            problem_count: 0,
            problems: Vec::new(),
            unmapped: Vec::new(),
            coverage: Coverage::default(),
            survey: None,
        })
    };

    // Fresh page without linked summary, with unlinked step and fresh-only step:
    // under `d`, unlinked and fresh steps are gone and empty message shows.
    let mut fresh_app = make_app(Status::Fresh);
    fresh_app.handle(Input::Open); // Area
    fresh_app.handle(Input::Down); // Fresh Op
    fresh_app.handle(Input::Open); // Fresh Op
    fresh_app.handle(Input::ToggleDrift);
    let fresh_buf = render(&fresh_app, COLOR, 105, 25);
    let fresh_text = screen(&fresh_buf);
    assert!(
        fresh_text.contains("When started, runs fresh."),
        "{fresh_text}"
    );
    assert!(!fresh_text.contains("Unlinked fresh step."), "{fresh_text}");
    assert!(!fresh_text.contains("Leaf"), "{fresh_text}");
    assert!(
        fresh_text.contains("Nothing here is out of date."),
        "{fresh_text}"
    );
    assert_role_cell(&fresh_buf, "Nothing here is out of date.", Role::Dim);
    // Navigation keys on empty filtered page (no selectable line) do not panic.
    for input in [
        Input::Down,
        Input::Up,
        Input::NextLink,
        Input::Open,
        Input::Back,
    ] {
        fresh_app.handle(input);
    }

    // Back to Ops (has linked summary, unlinked step, and fresh-only steps).
    let mut ops_app = make_app(Status::Fresh);
    ops_app.handle(Input::Open); // Area
    ops_app.handle(Input::Open); // Ops
    ops_app.handle(Input::ToggleDrift);
    let ops_buf = render(&ops_app, COLOR, 105, 25);
    let ops_text = screen(&ops_buf);
    assert!(
        ops_text.contains("When started, uses Fresh Op for work."),
        "{ops_text}"
    );
    assert!(!ops_text.contains("Unlinked step."), "{ops_text}");
    assert!(!ops_text.contains("Calls Fresh Op."), "{ops_text}");
    assert!(!ops_text.contains("Calls Stale Op."), "{ops_text}");
    assert!(
        ops_text.contains("Nothing here is out of date."),
        "{ops_text}"
    );
    let (_, sum_y) = find(&ops_buf, "When started, uses Fresh Op for work.");
    let (_, msg_y) = find(&ops_buf, "Nothing here is out of date.");
    assert_eq!(msg_y, sum_y + 2);
    assert_role_cell(&ops_buf, "Nothing here is out of date.", Role::Dim);
    // Cursor stays on summary; j/k/l don't panic, L opens the summary link, H returns.
    for input in [Input::Down, Input::Up, Input::NextLink] {
        ops_app.handle(input);
    }
    ops_app.handle(Input::Open);
    ops_app.handle(Input::Back);

    // Page with one stale link keeps only that line (plus linked summary) and hides the message.
    let mut stale_app = make_app(Status::Stale);
    stale_app.handle(Input::Open); // Area
    stale_app.handle(Input::Open); // Ops
    stale_app.handle(Input::ToggleDrift);
    let stale_text = screen(&render(&stale_app, COLOR, 105, 25));
    assert!(
        stale_text.contains("When started, uses Fresh Op for work."),
        "{stale_text}"
    );
    assert!(stale_text.contains("3. Calls Stale Op ~."), "{stale_text}");
    assert!(!stale_text.contains("Unlinked step."), "{stale_text}");
    assert!(!stale_text.contains("Calls Fresh Op."), "{stale_text}");
    assert!(
        !stale_text.contains("Nothing here is out of date."),
        "{stale_text}"
    );
}

#[test]
fn preview_shows_nested_steps_blank_before_nav_and_72_col_max() {
    let md = "# Area\n\nHolds Ops.\n\n## Caller\n\nWhen started, calls [Target](area/target).\n\n## Target\n\nRuns steps.\n\n1. Control step:\n   1. First nested step.\n   2. Second nested step.\n2. Final step.\n";
    let (system, _) = read_system(".rosetta/system.md", "# Sys\n\nArea.\n");
    let mut app = App::new(Snapshot {
        map: Map {
            system,
            areas: vec![area("area", md)],
            data: Vec::new(),
            swarm: None,
            problems: Vec::new(),
        },
        anchors: Anchors::default(),
        report: Report {
            procedures: vec![
                check("area/caller", Status::Fresh),
                check("area/target", Status::Fresh),
            ],
            ..Report::default()
        },
        problem_count: 0,
        problems: Vec::new(),
        unmapped: Vec::new(),
        coverage: Coverage::default(),
        survey: None,
    });
    app.handle(Input::Open); // Area
    app.handle(Input::Open); // Caller (summary selected -> previews Target)

    let buf_wide = render(&app, COLOR, 200, 40);
    let (panel_x, panel_y) = find(&buf_wide, "╭");
    let (panel_end_x, _) = find(&buf_wide, "╮");
    assert_eq!(panel_end_x - panel_x + 1, 72);

    // At 120 columns, preview width is min(72, rest - 10) = 43.
    let buf_med = render(&app, COLOR, 120, 40);
    let (med_x, _) = find(&buf_med, "╭");
    let (med_end_x, _) = find(&buf_med, "╮");
    assert_eq!(med_end_x - med_x + 1, 43);

    // Check nested steps, guides, and blank line before Appears in.
    let lines: Vec<String> = (panel_y..40).map(|y| row_text(&buf_wide, y)).collect();
    let idx_1 = lines
        .iter()
        .position(|l| l.contains("1. Control step:"))
        .unwrap();
    assert!(
        lines[idx_1 + 1].contains("│   1. First nested step."),
        "{}",
        lines[idx_1 + 1]
    );
    assert!(
        lines[idx_1 + 2].contains("│   2. Second nested step."),
        "{}",
        lines[idx_1 + 2]
    );
    assert!(
        lines[idx_1 + 3].contains("2. Final step."),
        "{}",
        lines[idx_1 + 3]
    );
    let inner_blank: String = lines[idx_1 + 4]
        .chars()
        .skip(usize::from(panel_x + 1))
        .take(usize::from(panel_end_x - panel_x - 1))
        .collect();
    assert!(inner_blank.trim().is_empty(), "{:?}", lines[idx_1 + 4]);
    assert!(
        lines[idx_1 + 5].contains("Appears in"),
        "{}",
        lines[idx_1 + 5]
    );
}

#[test]
fn first_map_waiting_screen_shows_area_progress_and_hides_when_passing() {
    let (system, _) = read_system(
        ".rosetta/system.md",
        "# Shop\n\nShop has [Alpha](alpha), [Beta](beta), and [Gamma](gamma).\n",
    );
    let beta_area = area(
        "beta",
        "# Beta\n\nBeta holds One.\n\n## One\n\nWhen started, runs.\n\n1. Finish.\n",
    );
    let gamma_area = area(
        "gamma",
        "# Gamma\n\nGamma holds Two.\n\n## Two\n\nWhen triggered, runs.\n\n1. Finish.\n",
    );

    let pending_app = App::new(Snapshot {
        map: Map {
            system: system.clone(),
            areas: vec![beta_area.clone(), gamma_area.clone()],
            data: Vec::new(),
            swarm: None,
            problems: Vec::new(),
        },
        anchors: Anchors::default(),
        report: Report {
            procedures: vec![check("gamma/two", Status::Fresh)],
            unanchored: vec!["beta/one".to_string()],
            ..Report::default()
        },
        problem_count: 0,
        problems: Vec::new(),
        unmapped: Vec::new(),
        coverage: Coverage {
            covered: 50,
            total: 100,
        },
        survey: None,
    });

    let pending_buf = render(&pending_app, COLOR, 120, 30);
    let pending_text = screen(&pending_buf);
    assert!(
        pending_text.contains("1 of 3 areas done · 0 pages written"),
        "{pending_text}"
    );
    assert!(
        pending_text.contains("Beta  not finished"),
        "{pending_text}"
    );
    assert!(pending_text.contains("Gamma  done"), "{pending_text}");

    let passing_app = App::new(Snapshot {
        map: Map {
            system,
            areas: vec![beta_area, gamma_area],
            data: Vec::new(),
            swarm: None,
            problems: Vec::new(),
        },
        anchors: Anchors::default(),
        report: Report {
            procedures: vec![
                check("beta/one", Status::Fresh),
                check("gamma/two", Status::Fresh),
            ],
            ..Report::default()
        },
        problem_count: 0,
        problems: Vec::new(),
        unmapped: Vec::new(),
        coverage: Coverage {
            covered: 100,
            total: 100,
        },
        survey: None,
    });

    let passing_buf = render(&passing_app, COLOR, 120, 30);
    let passing_text = screen(&passing_buf);
    assert!(!passing_text.contains("areas done"), "{passing_text}");
    assert!(!passing_text.contains("not started"), "{passing_text}");
    assert!(!passing_text.contains("being written"), "{passing_text}");
    assert!(!passing_text.contains("Gamma  done"), "{passing_text}");
}

#[test]
fn waiting_with_survey_marker_shows_studying_and_spinner_and_without_shows_prompt() {
    let dir = tempfile::TempDir::new().unwrap();
    rosetta::setup::init(dir.path()).unwrap();
    let without = App::new(rosetta::tui::load::load(dir.path()).unwrap());
    let without_text = screen(&render(&without, COLOR, 120, 30));
    assert!(
        without_text.contains("Waiting for your mapping agent"),
        "{without_text}"
    );
    assert!(
        without_text.contains("Press u to copy the prompt for your mapping agent."),
        "{without_text}"
    );
    assert!(
        !without_text.contains("Paste this into your mapping agent:"),
        "{without_text}"
    );
    assert!(!without_text.contains(MAP_PROMPT), "{without_text}");

    let mut snap = rosetta::tui::load::load(dir.path()).unwrap();
    snap.survey = Some((SystemTime::now() - Duration::from_secs(180), 420));
    let studying = App::new(snap);
    let buf = render(&studying, COLOR, 120, 30);
    let text = screen(&buf);
    assert!(text.contains("Your agent is studying the code"), "{text}");
    assert!(
        text.contains("It surveyed 420 lines of code and is planning the map."),
        "{text}"
    );
    assert!(text.contains("Started 3 min ago."), "{text}");
    let bar = row_text(&buf, 29);
    assert!(bar.contains("⠋ your agent is studying the code"), "{bar}");

    let mut one_snap = rosetta::tui::load::load(dir.path()).unwrap();
    one_snap.survey = Some((SystemTime::now(), 1));
    let one_text = screen(&render(&App::new(one_snap), COLOR, 120, 30));
    assert!(
        one_text.contains("It surveyed 1 line of code and is planning the map."),
        "{one_text}"
    );
}

#[test]
fn area_progress_uses_area_check_and_swarm_sections_and_checking_whole_map() {
    let dir = tempfile::TempDir::new().unwrap();
    rosetta::setup::init(dir.path()).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/a.rs"), "fn a() {}\n").unwrap();
    std::fs::write(dir.path().join("src/b.rs"), "fn b() {}\n").unwrap();
    let sha_a = rosetta::anchor::hash_span(
        dir.path(),
        "src/a.rs",
        rosetta::anchor::LineSpan::new(1, 1).unwrap(),
    )
    .unwrap();
    let sha_b = rosetta::anchor::hash_span(
        dir.path(),
        "src/b.rs",
        rosetta::anchor::LineSpan::new(1, 1).unwrap(),
    )
    .unwrap();

    std::fs::write(
        dir.path().join(".rosetta/system.md"),
        "# Shop\n\nShop has [Alpha](alpha) and [Beta](beta).\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join(".rosetta/system.md"),
        "# Shop\n\nShop has [Alpha](alpha) and [Beta](beta).\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join(".rosetta/areas/alpha.md"),
        "# Alpha\n\nAlpha holds One.\n\n## One\n\nWhen started, runs.\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join(".rosetta/areas/beta.md"),
        "# Beta\n\nBeta holds Two.\n\n## Two\n\nWhen triggered, runs.\n\n1. Finish.\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join(".rosetta/anchors.json"),
        format!(
            r#"{{"version":5,"procedures":{{"alpha/one":{{"sources":[{{"path":"src/a.rs","start_line":1,"end_line":1,"sha256":"{sha_a}"}}]}},"beta/two":{{"sources":[{{"path":"src/b.rs","start_line":1,"end_line":1,"sha256":"{sha_b}"}}]}}}}}}"#
        ),
    )
    .unwrap();

    let mut half_app = App::new(rosetta::tui::load::load(dir.path()).unwrap());
    half_app.resume_writing(Duration::from_secs(5), Instant::now());
    let half_text = screen(&render(&half_app, COLOR, 120, 30));
    assert!(
        half_text.contains("1 of 2 areas done · 2 pages written"),
        "{half_text}"
    );
    assert_eq!(
        half_text.matches("Alpha  being written").count(),
        1,
        "{half_text}"
    );
    assert_eq!(half_text.matches("Beta  done").count(), 1, "{half_text}");

    // Trigger spinner while writing with 1 of 2 areas done
    let t0 = Instant::now();
    std::fs::write(
        dir.path().join(".rosetta/areas/alpha.md"),
        "# Alpha\n\nAlpha holds One.\n\n## One\n\nWhen started, runs.\n\n<!-- touch -->\n",
    )
    .unwrap();
    half_app.reload(rosetta::tui::load::load(dir.path()).unwrap(), t0);
    let spinning_bar = row_text(&render(&half_app, COLOR, 120, 30), 29);
    assert!(
        spinning_bar.contains("⠋ your agent is writing the map · 1 of 2 areas done")
            && !spinning_bar.contains('%'),
        "{spinning_bar}"
    );

    std::fs::write(
        dir.path().join(".rosetta/system.md"),
        "# Shop\n\nShop has Alpha and Beta.\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join(".rosetta/areas/alpha.md"),
        "# Alpha\n\nAlpha holds One.\n\n## One\n\nWhen started, runs.\n\n1. Step.\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join(".rosetta/swarm.md"),
        "# Swarm\n\n## alpha\n\n- src/a.rs\n\n## beta\n\n- src/b.rs\n",
    )
    .unwrap();

    let swarm_done_app = App::new(rosetta::tui::load::load(dir.path()).unwrap());
    let swarm_text = screen(&render(&swarm_done_app, COLOR, 120, 30));
    assert!(
        swarm_text.contains("Checking the whole map"),
        "{swarm_text}"
    );
    assert!(swarm_text.contains("Alpha  done"), "{swarm_text}");
    assert!(swarm_text.contains("Beta  done"), "{swarm_text}");

    std::fs::remove_file(dir.path().join(".rosetta/swarm.md")).unwrap();
    let passing_snap = rosetta::tui::load::load(dir.path()).unwrap();
    assert!(
        passing_snap.problems.is_empty(),
        "{:?}",
        passing_snap.problems
    );
    let passing_app = App::new(passing_snap);
    let passing_text = screen(&render(&passing_app, COLOR, 120, 30));
    assert!(!passing_text.contains("areas done"), "{passing_text}");
    assert!(
        !passing_text.contains("Checking the whole map"),
        "{passing_text}"
    );
}

#[test]
fn stalled_hint_renders_after_idle_minute() {
    let t0 = Instant::now();
    let (system, _) = read_system(".rosetta/system.md", "# Shop\n\nShop.\n");
    let mut app = App::new(Snapshot {
        map: Map {
            system: system.clone(),
            areas: Vec::new(),
            data: Vec::new(),
            swarm: None,
            problems: Vec::new(),
        },
        anchors: Anchors::default(),
        report: Report {
            unanchored: vec!["a/one".to_string()],
            ..Report::default()
        },
        problem_count: 0,
        problems: Vec::new(),
        unmapped: Vec::new(),
        coverage: Coverage::default(),
        survey: None,
    });
    let mut changed = Snapshot {
        map: Map {
            system,
            areas: Vec::new(),
            data: Vec::new(),
            swarm: None,
            problems: Vec::new(),
        },
        anchors: Anchors::default(),
        report: Report {
            unanchored: vec!["a/one".to_string(), "a/two".to_string()],
            ..Report::default()
        },
        problem_count: 0,
        problems: Vec::new(),
        unmapped: Vec::new(),
        coverage: Coverage::default(),
        survey: None,
    };
    changed.map.system.as_mut().unwrap().name = "Shop 2".to_string();
    app.reload(changed, t0);
    app.tick(t0 + Duration::from_secs(121));
    let buf = render(&app, COLOR, 120, 30);
    let bar = row_text(&buf, 29);
    assert!(
        bar.contains("the map is not finished · last change 2 min ago"),
        "{bar}"
    );
}

#[test]
fn skeleton_map_with_problems_shows_being_written_never_matches_or_problems() {
    let dir = tempfile::TempDir::new().unwrap();
    rosetta::setup::init(dir.path()).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/a.rs"), "fn a() {}\n").unwrap();
    let sha = rosetta::anchor::hash_span(
        dir.path(),
        "src/a.rs",
        rosetta::anchor::LineSpan::new(1, 1).unwrap(),
    )
    .unwrap();
    std::fs::write(
        dir.path().join(".rosetta/system.md"),
        "# Shop\n\nShop has Alpha.\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join(".rosetta/areas/alpha.md"),
        "# Alpha\n\nAlpha holds One.\n\n## One\n\nWhen started, runs.\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join(".rosetta/anchors.json"),
        format!(
            r#"{{"version":5,"procedures":{{"alpha/one":{{"sources":[{{"path":"src/a.rs","start_line":1,"end_line":1,"sha256":"{sha}"}}]}}}}}}"#
        ),
    )
    .unwrap();

    let skeleton_snap = rosetta::tui::load::load(dir.path()).unwrap();
    assert!(!skeleton_snap.passes());
    assert!(skeleton_snap.problem_count > 0);
    let mut skeleton_app = App::new(skeleton_snap);
    skeleton_app.resume_writing(Duration::from_secs(30), Instant::now());
    let skeleton_buf = render(&skeleton_app, COLOR, 120, 30);
    let skeleton_text = screen(&skeleton_buf);
    assert!(
        skeleton_text.contains("● the map is being written"),
        "{skeleton_text}"
    );
    assert!(
        !skeleton_text.contains("map matches the code"),
        "{skeleton_text}"
    );
    assert!(!skeleton_text.contains("problems"), "{skeleton_text}");
    let bar = row_text(&skeleton_buf, 29);
    assert!(bar.contains("● the map is being written"), "{bar}");

    std::fs::write(
        dir.path().join(".rosetta/areas/alpha.md"),
        "# Alpha\n\nAlpha holds One.\n\n## One\n\nWhen started, runs.\n\n1. Step.\n",
    )
    .unwrap();
    let passing_snap = rosetta::tui::load::load(dir.path()).unwrap();
    assert!(
        passing_snap.passes(),
        "problems: {:?}, unanchored: {:?}, orphans: {:?}",
        passing_snap.problems,
        passing_snap.report.unanchored,
        passing_snap.report.orphans
    );
    let passing_app = App::new(passing_snap);
    let passing_text = screen(&render(&passing_app, COLOR, 120, 30));
    assert!(
        passing_text.contains("● map matches the code"),
        "{passing_text}"
    );
}

#[test]
fn system_screen_wraps_long_titles_and_progress_beside_rose_at_80x24() {
    let dir = tempfile::TempDir::new().unwrap();
    rosetta::setup::init(dir.path()).unwrap();
    std::fs::write(
        dir.path().join(".rosetta/areas/ops.md"),
        "# Ops\n\nOps.\n\n## Start\n\nWhen started, runs.\n",
    )
    .unwrap();
    let mut waiting_app = App::new(rosetta::tui::load::load(dir.path()).unwrap());
    waiting_app.resume_writing(Duration::from_secs(5), Instant::now());
    let waiting_buf = render(&waiting_app, COLOR, 80, 24);
    let waiting_col: Vec<String> = (0..24)
        .map(|y| {
            (46..80)
                .map(|x| waiting_buf[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect();
    let title_row = waiting_col
        .iter()
        .position(|line| line == "Your mapping agent is writing")
        .expect("wrapped waiting title first row missing");
    assert_eq!(waiting_col[title_row + 1], "the map");
    assert!(
        waiting_col[title_row + 2].starts_with("────"),
        "expected rule under wrapped title, got {:?}",
        waiting_col[title_row + 2]
    );

    let system_name = "Alpha Beta Gamma Delta Epsilon Zeta Eta Theta Iota";
    assert_eq!(system_name.len(), 50);
    std::fs::write(
        dir.path().join(".rosetta/system.md"),
        format!("# {system_name}\n\nSystem summary.\n"),
    )
    .unwrap();
    let mut swarm_md = String::from("# Swarm\n\n");
    for i in 0..10 {
        swarm_md.push_str(&format!("## a{i}\n\n- src/a.rs\n\n"));
    }
    std::fs::write(dir.path().join(".rosetta/swarm.md"), swarm_md).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/a.rs"), "fn a() {}\n").unwrap();
    let sha = rosetta::anchor::hash_span(
        dir.path(),
        "src/a.rs",
        rosetta::anchor::LineSpan::new(1, 1).unwrap(),
    )
    .unwrap();
    let mut ops_md = String::from("# Ops\n\nOps.\n");
    let mut procs = Vec::new();
    for i in 0..100 {
        ops_md.push_str(&format!("\n## P{i}\n\nWhen p{i}, runs.\n\n1. Step.\n"));
        procs.push(format!(
            r#""ops/p{i}":{{"sources":[{{"path":"src/a.rs","start_line":1,"end_line":1,"sha256":"{sha}"}}]}}"#
        ));
    }
    std::fs::write(dir.path().join(".rosetta/areas/ops.md"), ops_md).unwrap();
    std::fs::write(
        dir.path().join(".rosetta/anchors.json"),
        format!(r#"{{"version":5,"procedures":{{{}}}}}"#, procs.join(",")),
    )
    .unwrap();

    let mut app = App::new(rosetta::tui::load::load(dir.path()).unwrap());
    app.resume_writing(Duration::from_secs(5), Instant::now());
    let buf = render(&app, COLOR, 80, 24);
    let col: Vec<String> = (0..24)
        .map(|y| {
            (46..80)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect();
    let name_row = col
        .iter()
        .position(|line| line == "Alpha Beta Gamma Delta Epsilon")
        .expect("wrapped 50-char system name first row missing");
    assert_eq!(col[name_row + 1], "Zeta Eta Theta Iota");
    assert!(
        col[name_row + 2].starts_with("────"),
        "expected rule under wrapped system name, got {:?}",
        col[name_row + 2]
    );
    let progress_row = col
        .iter()
        .position(|line| line == "0 of 10 areas done · 100 pages")
        .unwrap_or_else(|| panic!("wrapped 38-char progress line first row missing:\n{col:#?}"));
    assert_eq!(col[progress_row + 1], "written");
}

#[test]
fn map_states_render_distinct_lines_bars_notes_and_area_rows() {
    let (system, _) = read_system(
        ".rosetta/system.md",
        "# Shop\n\nShop has [Alpha](alpha) and [Beta](beta).\n",
    );
    let alpha_area = area(
        "alpha",
        "# Alpha\n\nAlpha holds One.\n\n## One\n\nWhen started, runs.\n\n1. Finish.\n",
    );
    let beta_area = area(
        "beta",
        "# Beta\n\nBeta holds Two.\n\n## Two\n\nWhen triggered, runs.\n\n1. Finish.\n",
    );

    // Writing state: dim map line & bar, no problem/unfinished note, area rows say being written / done
    let mut writing = App::new(Snapshot {
        map: Map {
            system: system.clone(),
            areas: vec![alpha_area.clone(), beta_area.clone()],
            data: Vec::new(),
            swarm: None,
            problems: Vec::new(),
        },
        anchors: Anchors::default(),
        report: Report {
            procedures: vec![check("beta/two", Status::Fresh)],
            unanchored: vec!["alpha/one".to_string()],
            ..Report::default()
        },
        problem_count: 0,
        problems: Vec::new(),
        unmapped: Vec::new(),
        coverage: Coverage::default(),
        survey: None,
    });
    writing.resume_writing(Duration::from_secs(30), Instant::now());
    let w_buf = render(&writing, COLOR, 120, 30);
    let w_text = screen(&w_buf);
    assert!(w_text.contains("● the map is being written"), "{w_text}");
    assert!(w_text.contains("Alpha  being written"), "{w_text}");
    assert!(w_text.contains("Beta  done"), "{w_text}");
    assert!(!w_text.contains("Press u"), "{w_text}");
    let w_bar = row_text(&w_buf, 29);
    assert!(w_bar.contains("● the map is being written"), "{w_bar}");

    // Unfinished state: dim map line & bar, Press u note, area rows say not finished / done
    let unfinished = App::new(Snapshot {
        map: Map {
            system: system.clone(),
            areas: vec![alpha_area.clone(), beta_area.clone()],
            data: Vec::new(),
            swarm: None,
            problems: Vec::new(),
        },
        anchors: Anchors::default(),
        report: Report {
            procedures: vec![check("beta/two", Status::Fresh)],
            unanchored: vec!["alpha/one".to_string()],
            ..Report::default()
        },
        problem_count: 0,
        problems: Vec::new(),
        unmapped: Vec::new(),
        coverage: Coverage::default(),
        survey: None,
    });
    let u_buf = render(&unfinished, COLOR, 120, 30);
    let u_text = screen(&u_buf);
    assert!(u_text.contains("● the map is not finished"), "{u_text}");
    assert!(
        u_text.contains("The map is not finished. Press u to copy the prompt"),
        "{u_text}"
    );
    assert!(u_text.contains("Alpha  not finished"), "{u_text}");
    assert!(u_text.contains("Beta  done"), "{u_text}");
    let u_bar = row_text(&u_buf, 29);
    assert!(u_bar.contains("● the map is not finished"), "{u_bar}");

    // Problems(2) plural: default fg map line & bar, Press u note, area row says 2 problems, area bar says 2 problems in this area
    let mut problems_app = App::new(Snapshot {
        map: Map {
            system,
            areas: vec![alpha_area, beta_area],
            data: Vec::new(),
            swarm: None,
            problems: Vec::new(),
        },
        anchors: Anchors::default(),
        report: Report {
            procedures: vec![
                check("alpha/one", Status::Fresh),
                check("beta/two", Status::Fresh),
            ],
            ..Report::default()
        },
        problem_count: 2,
        problems: vec![
            rosetta::map::Problem {
                file: ".rosetta/areas/alpha.md".to_string(),
                line: 5,
                message: "first".to_string(),
            },
            rosetta::map::Problem {
                file: ".rosetta/areas/alpha.md".to_string(),
                line: 9,
                message: "second".to_string(),
            },
        ],
        unmapped: Vec::new(),
        coverage: Coverage::default(),
        survey: None,
    });
    let p_buf = render(&problems_app, COLOR, 120, 30);
    let p_text = screen(&p_buf);
    assert!(p_text.contains("● 2 problems in the map"), "{p_text}");
    assert!(
        p_text.contains("The map has 2 problems. Press u to copy the prompt"),
        "{p_text}"
    );
    assert!(p_text.contains("Alpha  2 problems"), "{p_text}");
    assert!(!p_text.contains("Beta  1 problem"), "{p_text}");
    assert!(!p_text.contains("Beta  2 problems"), "{p_text}");
    let (px, py) = find(&p_buf, "● 2 problems in the map");
    assert_eq!(p_buf[(px, py)].fg, ratatui::style::Color::Reset);
    let p_bar = row_text(&p_buf, 29);
    assert!(p_bar.contains("● 2 problems in the map"), "{p_bar}");

    assert_eq!(problems_app.handle(Input::Open), Action::Continue);
    let area_bar = row_text(&render(&problems_app, COLOR, 120, 30), 29);
    assert!(area_bar.contains("● 2 problems in this area"), "{area_bar}");
}

#[test]
fn finished_map_with_one_repeated_block_problem_never_claims_writing_or_unfinished() {
    let (system, _) = read_system(
        ".rosetta/system.md",
        "# Shop\n\nShop has [Alpha](alpha), [Beta](beta), and [Training](training).\n",
    );
    let alpha_area = area(
        "alpha",
        "# Alpha\n\nAlpha.\n\n## One\n\nWhen started, runs.\n\n1. Finish.\n",
    );
    let beta_area = area(
        "beta",
        "# Beta\n\nBeta.\n\n## Two\n\nWhen triggered, runs.\n\n1. Finish.\n",
    );
    let training_area = area(
        "training",
        "# Training\n\nTraining.\n\n## Train\n\nWhen trained, runs.\n\n1. Finish.\n",
    );

    let mut app = App::new(Snapshot {
        map: Map {
            system,
            areas: vec![alpha_area, beta_area, training_area],
            data: Vec::new(),
            swarm: None,
            problems: Vec::new(),
        },
        anchors: Anchors::default(),
        report: Report {
            procedures: vec![
                check("alpha/one", Status::Fresh),
                check("beta/two", Status::Fresh),
                check("training/train", Status::Fresh),
            ],
            ..Report::default()
        },
        problem_count: 1,
        problems: vec![rosetta::map::Problem {
            file: ".rosetta/areas/training.md".to_string(),
            line: 7,
            message: "repeated block".to_string(),
        }],
        unmapped: Vec::new(),
        coverage: Coverage::default(),
        survey: None,
    });

    let sys_buf = render(&app, COLOR, 120, 30);
    let sys_text = screen(&sys_buf);
    assert!(sys_text.contains("● 1 problem in the map"), "{sys_text}");
    assert!(
        sys_text.contains("The map has 1 problem. Press u to copy the prompt"),
        "{sys_text}"
    );
    assert!(sys_text.contains("Training  1 problem"), "{sys_text}");
    assert!(!sys_text.contains("Alpha  1 problem"), "{sys_text}");
    assert!(!sys_text.contains("Beta  1 problem"), "{sys_text}");
    assert!(!sys_text.contains("being written"), "{sys_text}");
    assert!(!sys_text.contains("not finished"), "{sys_text}");
    assert!(!sys_text.contains("done"), "{sys_text}");

    // Open Training (third area)
    assert_eq!(app.handle(Input::Down), Action::Continue);
    assert_eq!(app.handle(Input::Down), Action::Continue);
    assert_eq!(app.handle(Input::Open), Action::Continue);
    let area_bar = row_text(&render(&app, COLOR, 120, 30), 29);
    assert!(area_bar.contains("● 1 problem in this area"), "{area_bar}");
}

#[test]
fn waiting_map_with_pages_when_not_writing_shows_prompt() {
    let dir = tempfile::TempDir::new().unwrap();
    rosetta::setup::init(dir.path()).unwrap();
    std::fs::write(
        dir.path().join(".rosetta/areas/ops.md"),
        "# Ops\n\nOps.\n\n## Start\n\nWhen started, runs.\n",
    )
    .unwrap();
    let app = App::new(rosetta::tui::load::load(dir.path()).unwrap());
    let text = screen(&render(&app, COLOR, 120, 30));
    assert!(text.contains("Waiting for your mapping agent"), "{text}");
    assert!(
        text.contains("Press u to copy the prompt for your mapping agent."),
        "{text}"
    );
    assert!(
        !text.contains("Paste this into your mapping agent:"),
        "{text}"
    );
    assert!(!text.contains(MAP_PROMPT), "{text}");
    assert!(
        !text.contains("Your mapping agent is writing the map"),
        "{text}"
    );
}

#[test]
fn area_bar_follows_map_state_across_writing_unfinished_and_problems() {
    let (system, _) = read_system(".rosetta/system.md", "# Shop\n\nShop has [Alpha](alpha).\n");
    let alpha_area = area(
        "alpha",
        "# Alpha\n\nAlpha.\n\n## One\n\nWhen started, runs.\n\n1. Finish.\n",
    );
    let base_snapshot = |swarm| Snapshot {
        map: Map {
            system: system.clone(),
            areas: vec![alpha_area.clone()],
            data: Vec::new(),
            swarm,
            problems: Vec::new(),
        },
        anchors: Anchors::default(),
        report: Report {
            procedures: vec![check("alpha/one", Status::Fresh)],
            ..Report::default()
        },
        problem_count: 1,
        problems: vec![rosetta::map::Problem {
            file: ".rosetta/areas/alpha.md".to_string(),
            line: 5,
            message: "repeated block".to_string(),
        }],
        unmapped: Vec::new(),
        coverage: Coverage::default(),
        survey: None,
    };

    let mut writing = App::new(base_snapshot(Some(Vec::new())));
    let now = writing.now_frame();
    writing.resume_writing(Duration::from_secs(20), now);
    assert_eq!(writing.handle(Input::Open), Action::Continue);
    let w_buf = render(&writing, COLOR, 120, 30);
    let w_bar = row_text(&w_buf, 29);
    assert!(w_bar.contains("● this area is being written"), "{w_bar}");
    let (wx, wy) = find(&w_buf, "● this area is being written");
    assert_eq!(w_buf[(wx, wy)].fg, COLOR.style(Role::Dim).fg.unwrap());

    let mut unfinished = App::new(base_snapshot(Some(Vec::new())));
    assert_eq!(unfinished.handle(Input::Open), Action::Continue);
    let u_buf = render(&unfinished, COLOR, 120, 30);
    let u_bar = row_text(&u_buf, 29);
    assert!(u_bar.contains("● this area is not finished"), "{u_bar}");
    let (ux, uy) = find(&u_buf, "● this area is not finished");
    assert_eq!(u_buf[(ux, uy)].fg, COLOR.style(Role::Dim).fg.unwrap());

    let mut problems = App::new(base_snapshot(None));
    assert_eq!(problems.handle(Input::Open), Action::Continue);
    let p_buf = render(&problems, COLOR, 120, 30);
    let p_bar = row_text(&p_buf, 29);
    assert!(p_bar.contains("● 1 problem in this area"), "{p_bar}");
    let (px, py) = find(&p_buf, "● 1 problem in this area");
    assert_eq!(p_buf[(px, py)].fg, ratatui::style::Color::Reset);
}
