use std::time::Instant;

use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};
use ratatui::Terminal;
use rosetta::anchor::{Anchors, Coverage, LineSpan, ProcedureCheck, Report, Source, Status};
use rosetta::map::read::{read_area, read_system};
use rosetta::map::Map;
use rosetta::review::{Change, ChangeMapState, Flag};
use rosetta::tui::app::{Action, App, Input, Mode, PickerEntry};
use rosetta::tui::load::Snapshot;
use rosetta::tui::review::Review;
use rosetta::tui::style::{
    color, Role, Theme, REVIEW_ADDED_BG, REVIEW_CHANGED_BG, REVIEW_CHANGED_FG, REVIEW_REMOVED_BG,
};
use rosetta::tui::ui::draw;
use rosetta::tui::view::Target;

fn map_from(area_md: &str) -> Map {
    let (system, _) = read_system(".rosetta/system.md", "# Sys\n\nSystem.\n");
    let (area, problems) = read_area(".rosetta/areas/a.md", "a", area_md);
    assert!(problems.is_empty(), "{problems:?}");
    Map {
        system,
        areas: vec![area.unwrap()],
        data: Vec::new(),
        swarm: None,
        problems: Vec::new(),
    }
}

fn snapshot_from(map: Map, passing: bool) -> Snapshot {
    let status = if passing {
        Status::Fresh
    } else {
        Status::Stale
    };
    let procedures = map
        .procedure_ids()
        .into_iter()
        .map(|id| ProcedureCheck {
            id,
            status,
            sources: Vec::new(),
        })
        .collect();
    Snapshot {
        map,
        anchors: Anchors::default(),
        report: Report {
            procedures,
            ..Report::default()
        },
        problem_count: 0,
        problems: Vec::new(),
        unmapped: Vec::new(),
        coverage: Coverage::default(),
        survey: None,
    }
}

const BEFORE_MD: &str = "\
# Area

Holds Entry.

## Entry

When started, runs.

1. Call [helper](a/helper).

## Helper

Old helper summary.

1. Old step.
";

const AFTER_MD: &str = "\
# Area

Holds Entry.

## Entry

When started, runs fast.

1. Call [helper](a/helper).

## Helper

New helper summary.

1. New step.
";

#[test]
fn rows_are_changed_pages_in_reading_order_and_l_h_do_nothing() {
    let before = map_from(BEFORE_MD);
    let after = snapshot_from(map_from(AFTER_MD), true);
    let mut review = Review::new(
        "main".to_string(),
        "working tree".to_string(),
        before,
        Anchors::default(),
    );
    review.update(&after);

    let rows = review.rows();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].id, "a/entry");
    assert_eq!(rows[0].path, vec!["Area"]);
    assert_eq!(rows[1].id, "a/helper");
    assert_eq!(rows[1].path, vec!["Area", "Entry"]);

    let mut app = App::new_review(after, review);
    app.handle(Input::NextLink);
    assert_eq!(app.target(), &Target::Review);
    assert_eq!(app.review().unwrap().rows().len(), 2);
    app.handle(Input::PrevLink);
    assert_eq!(app.target(), &Target::Review);
}

#[test]
fn update_tracks_passing_and_failing_snapshots() {
    let before = map_from(BEFORE_MD);
    let failing = snapshot_from(map_from(AFTER_MD), false);
    let passing = snapshot_from(map_from(AFTER_MD), true);
    let mut review = Review::new(
        "main".to_string(),
        "working tree".to_string(),
        before,
        Anchors::default(),
    );

    review.update(&failing);
    assert!(review.comparison().is_none());
    assert!(review.rows().is_empty());

    review.update(&passing);
    assert!(review.comparison().is_some());
    assert_eq!(review.rows().len(), 2);

    review.update(&failing);
    assert!(review.comparison().is_none());
    assert!(review.rows().is_empty());
}

#[test]
fn app_review_navigation_teleport_and_reload() {
    let before = map_from(BEFORE_MD);
    let after = snapshot_from(map_from(AFTER_MD), true);
    let review = Review::new(
        "main".to_string(),
        "working tree".to_string(),
        before,
        Anchors::default(),
    );
    let mut app = App::new_review(after, review);

    assert_eq!(app.target(), &Target::Review);
    assert!(app.review().is_some());
    assert_eq!(app.handle(Input::ToggleDrift), Action::Continue);
    assert!(!app.drift_only());
    assert_eq!(app.handle(Input::CopyPrompt), Action::Continue);

    // L on a root opens its procedure with Review first in the path.
    assert_eq!(app.handle(Input::Open), Action::Continue);
    assert_eq!(app.target(), &Target::Procedure("a/entry".to_string()));
    assert_eq!(app.path()[0].target, Target::Review);
    assert_eq!(app.path()[1].target, Target::Area("a".to_string()));

    // H pops back to Area, then Review.
    app.handle(Input::Back);
    assert_eq!(app.target(), &Target::Area("a".to_string()));
    app.handle(Input::Back);
    assert_eq!(app.target(), &Target::Review);

    // Finder teleport in review mode keeps Review first.
    app.handle(Input::StartSearch);
    for c in "helper".chars() {
        app.handle(Input::Char(c));
    }
    app.handle(Input::Confirm);
    assert_eq!(app.target(), &Target::Procedure("a/helper".to_string()));
    assert_eq!(app.path()[0].target, Target::Review);

    // Reload with failing snapshot clears comparison and keeps Review first.
    let failing = snapshot_from(map_from(AFTER_MD), false);
    app.reload(failing, Instant::now());
    assert!(app.review().unwrap().comparison().is_none());
    assert_eq!(app.path()[0].target, Target::Review);
}

fn render(app: &App, theme: Theme) -> Buffer {
    let backend = TestBackend::new(120, 40);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| draw(frame, app, theme))
        .expect("draw succeeds");
    terminal.backend().buffer().clone()
}

fn buffer_text(buf: &Buffer) -> String {
    let mut out = String::new();
    for y in 0..buf.area.height {
        let mut line = String::new();
        for x in 0..buf.area.width {
            line.push_str(buf[(x, y)].symbol());
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

fn find_cell(buf: &Buffer, needle: &str) -> Option<(u16, u16)> {
    let chars: Vec<char> = needle.chars().collect();
    for y in 0..buf.area.height {
        for x in 0..=buf.area.width.saturating_sub(chars.len() as u16) {
            if chars
                .iter()
                .enumerate()
                .all(|(i, c)| buf[(x + i as u16, y)].symbol() == c.to_string())
            {
                return Some((x, y));
            }
        }
    }
    None
}

const TWO_ROOT_BEFORE: &str = "\
# Area

Holds Entry and Second.

## Entry

When started, runs.

1. Call [helper](a/helper).

## Second

When called, finishes.

1. Old word here.

## Helper

Old helper summary.

1. Old helper step.
";

const TWO_ROOT_AFTER: &str = "\
# Area

Holds Entry and Second.

## Entry

When started, runs fast.

1. Call [helper](a/helper).

## Second

When called, finishes.

1. New word here.

## Helper

New helper summary.

1. New helper step.

## Quiet

Unchanged text with changed code.

1. Same step.
";

#[test]
fn review_screen_waiting_then_ready_and_no_color() {
    let mut before = map_from(TWO_ROOT_BEFORE);
    let (quiet_area, _) = read_area(
        ".rosetta/areas/a.md",
        "a",
        &format!(
            "{TWO_ROOT_BEFORE}\n## Quiet\n\nUnchanged text with changed code.\n\n1. Same step.\n"
        ),
    );
    before.areas = vec![quiet_area.unwrap()];
    let mut before_anchors = Anchors::default();
    before_anchors.procedures.insert(
        "a/quiet".to_string(),
        vec![Source {
            path: "src/q.rs".to_string(),
            span: LineSpan::new(1, 2).unwrap(),
            sha256: "old".to_string(),
        }],
    );

    let mut failing = snapshot_from(map_from(TWO_ROOT_AFTER), false);
    // Two issues: make 2 procedures stale and the rest fresh.
    for (i, proc) in failing.report.procedures.iter_mut().enumerate() {
        proc.status = if i < 2 { Status::Stale } else { Status::Fresh };
    }

    let review = Review::new(
        "main".to_string(),
        "working tree".to_string(),
        before,
        before_anchors,
    );
    let mut app = App::new_review(failing, review);

    let wait_buf = render(&app, Theme { color: true });
    let wait_text = buffer_text(&wait_buf);
    assert!(
        wait_text.contains("Your agent is preparing the review"),
        "{wait_text}"
    );
    assert!(wait_text.contains("0 of 2 pages done"), "{wait_text}");
    assert!(wait_text.contains("waiting"), "{wait_text}");

    let mut passing = snapshot_from(map_from(TWO_ROOT_AFTER), true);
    passing.anchors.procedures.insert(
        "a/quiet".to_string(),
        vec![Source {
            path: "src/q.rs".to_string(),
            span: LineSpan::new(1, 2).unwrap(),
            sha256: "new".to_string(),
        }],
    );
    app.reload(passing, Instant::now());

    // Move cursor to Second so preview shows "Old" (removed) and "New" (added).
    app.handle(Input::Down);
    let ready_buf = render(&app, Theme { color: true });
    let ready_text = buffer_text(&ready_buf);
    assert!(ready_text.contains("What this change does"), "{ready_text}");
    assert!(ready_text.contains("main + working tree"), "{ready_text}");
    assert!(!ready_text.contains("Area  Entry · Second"), "{ready_text}");
    assert!(ready_text.contains(" changes "), "{ready_text}");
    assert!(ready_text.contains("Entry"), "{ready_text}");
    assert!(ready_text.contains("Second"), "{ready_text}");
    assert!(ready_text.contains("changed"), "{ready_text}");
    assert!(ready_text.contains("3 changed pages"), "{ready_text}");
    assert!(
        ready_text.contains("1 other page had code edits that do not change what they do."),
        "{ready_text}"
    );
    assert!(
        !ready_text.lines().any(|line| line.trim() == "Area"),
        "entry-point root should not have a line under it holding its area: {ready_text}"
    );

    let (ox, oy) = find_cell(&ready_buf, "Old").expect("Old word rendered");
    assert!(
        ready_buf[(ox, oy)].modifier.contains(Modifier::CROSSED_OUT),
        "removed word should have CROSSED_OUT"
    );
    assert!(
        !ready_buf[(ox, oy)].modifier.contains(Modifier::DIM),
        "removed word should not have DIM"
    );
    assert_eq!(
        ready_buf[(ox, oy)].bg,
        REVIEW_REMOVED_BG,
        "removed word should have REVIEW_REMOVED_BG"
    );
    let (nx, ny) = find_cell(&ready_buf, "New").expect("New word rendered");
    assert_eq!(
        ready_buf[(nx, ny)].bg,
        REVIEW_ADDED_BG,
        "added word should have REVIEW_ADDED_BG"
    );

    // NO_COLOR renders [changed], [- and {+.
    let no_color_buf = render(&app, Theme { color: false });
    let no_color_text = buffer_text(&no_color_buf);
    assert!(no_color_text.contains("[changed]"), "{no_color_text}");
    assert!(no_color_text.contains("[-"), "{no_color_text}");
    assert!(no_color_text.contains("{+"), "{no_color_text}");
}

#[test]
fn review_page_queries_for_changed_added_unchanged_and_waiting() {
    let before = map_from(
        "\
# Area

Holds Top, Quiet.

## Top

Starts work.

1. Call [leaf](a/leaf).

## Leaf

Old leaf summary.

1. Old step.

## Quiet

Unchanged entry.

1. Call [still](a/still).

## Still

Still summary.

1. Still step.
",
    );
    let now_map = map_from(
        "\
# Area

Holds Top, Quiet.

## Top

Starts work.

1. Call [leaf](a/leaf).

## Leaf

New leaf summary.

1. Old step and [fresh](a/fresh).

## Fresh

Added page.

1. Added step.

## Quiet

Unchanged entry.

1. Call [still](a/still).

## Still

Still summary.

1. Still step.
",
    );
    let failing = snapshot_from(now_map.clone(), false);
    let passing = snapshot_from(now_map.clone(), true);
    let mut review = Review::new(
        "main".to_string(),
        "working tree".to_string(),
        before,
        Anchors::default(),
    );

    review.update(&failing);
    assert_eq!(review.change_of("a/leaf"), None);
    assert!(!review.marks_link("a/top"));
    assert!(review.corrected("a/leaf", &now_map).is_none());

    review.update(&passing);
    assert_eq!(review.change_of("a/leaf"), Some(Change::Changed));
    assert_eq!(review.change_of("a/fresh"), Some(Change::Added));
    assert_eq!(review.change_of("a/top"), None);
    assert_eq!(review.change_of("a/still"), None);

    assert!(review.marks_link("a/leaf"));
    assert!(review.marks_link("a/fresh"));
    assert!(review.marks_link("a/top"));
    assert!(!review.marks_link("a/quiet"));
    assert!(!review.marks_link("a/still"));

    assert!(review.corrected("a/leaf", &now_map).is_some());
    assert!(review.corrected("a/still", &now_map).is_none());
}

#[test]
fn changed_page_renders_word_corrections_removed_step_and_skips_it_with_j() {
    let before = map_from(
        "\
# Area

Holds Flow.

## Flow

Runs old work.

1. Check `alpha` input.
2. Old removed step.
3. Keep `beta` step.
",
    );
    let now_map = map_from(
        "\
# Area

Holds Flow.

## Flow

Runs old work.

1. Check `gamma` input.
2. Keep `beta` step.
3. Added final step.
",
    );
    let now_snap = snapshot_from(now_map, true);
    let mut review = Review::new(
        "main".to_string(),
        "working tree".to_string(),
        before,
        Anchors::default(),
    );
    review.update(&now_snap);

    let mut app = App::new_review(now_snap, review);
    app.handle(Input::Open);
    assert_eq!(app.target(), &Target::Procedure("a/flow".to_string()));

    let color_buf = render(&app, Theme { color: true });
    let color_text = buffer_text(&color_buf);
    assert!(color_text.contains("changed"), "{color_text}");
    assert!(
        color_text.contains("1. Check alpha gamma input."),
        "{color_text}"
    );
    assert!(color_text.contains("Old removed step."), "{color_text}");
    assert!(!color_text.contains("2. Old removed step."), "{color_text}");
    assert!(color_text.contains("2. Keep beta step."), "{color_text}");
    assert!(color_text.contains("3. Added final step."), "{color_text}");

    let alpha_pos = find_cell(&color_buf, "alpha").expect("alpha rendered");
    assert!(color_buf[alpha_pos]
        .modifier
        .contains(Modifier::CROSSED_OUT));
    assert!(!color_buf[alpha_pos].modifier.contains(Modifier::DIM));
    assert_eq!(color_buf[alpha_pos].bg, REVIEW_REMOVED_BG);
    let gamma_pos = find_cell(&color_buf, "gamma").expect("gamma rendered");
    assert_eq!(color_buf[gamma_pos].bg, REVIEW_ADDED_BG);
    let removed_pos = find_cell(&color_buf, "Old removed step.").expect("removed step rendered");
    assert!(color_buf[removed_pos]
        .modifier
        .contains(Modifier::CROSSED_OUT));
    assert!(!color_buf[removed_pos].modifier.contains(Modifier::DIM));
    assert_eq!(color_buf[removed_pos].bg, REVIEW_REMOVED_BG);
    let added_pos = find_cell(&color_buf, "Added final step.").expect("added step rendered");
    assert_eq!(color_buf[added_pos].bg, REVIEW_ADDED_BG);

    // Cursor starts on step 1; `j` skips the removed step and lands on step 2 (`Keep`).
    assert_eq!(app.cursor(), 0);
    app.handle(Input::Down);
    assert_eq!(app.cursor(), 1);
    let after_j = app.items();
    assert!(format!("{:?}", after_j[app.cursor()].kind).contains("Keep"));

    let no_color_buf = render(&app, Theme { color: false });
    let no_color_text = buffer_text(&no_color_buf);
    assert!(no_color_text.contains("[changed]"), "{no_color_text}");
    assert!(no_color_text.contains("[-`alpha`-]"), "{no_color_text}");
    assert!(no_color_text.contains("{+`gamma`+}"), "{no_color_text}");
    assert!(
        no_color_text.contains("[-Old removed step.-]"),
        "{no_color_text}"
    );
    assert!(
        no_color_text.contains("{+Added final step.+}"),
        "{no_color_text}"
    );
}

#[test]
fn added_removed_pages_and_amber_links() {
    let before = map_from(
        "\
# Area

Holds Entry and Gone.

## Entry

When started, runs.

1. Use [helper](a/helper) and [quiet](a/quiet).

## Helper

Old helper summary.

1. Old helper step.

## Quiet

Quiet summary.

1. Quiet step.

## Gone

Old gone summary.

1. Gone step.
",
    );
    let now_map = map_from(
        "\
# Area

Holds Entry.

## Entry

When started, runs.

1. Use [helper](a/helper) and [quiet](a/quiet).

## Helper

New helper summary.

1. Call [fresh](a/fresh).

## Quiet

Quiet summary.

1. Quiet step.

## Fresh

Added fresh summary.

1. Fresh step.
",
    );
    let now_snap = snapshot_from(now_map, true);
    let mut review = Review::new(
        "main".to_string(),
        "working tree".to_string(),
        before,
        Anchors::default(),
    );
    review.update(&now_snap);

    let mut app = App::new_review(now_snap, review);
    // Open Helper (canonical path Area > Entry > Helper), H to Entry.
    app.handle(Input::Open);
    assert_eq!(app.target(), &Target::Procedure("a/helper".to_string()));
    app.handle(Input::Back);
    assert_eq!(app.target(), &Target::Procedure("a/entry".to_string()));

    // On unchanged Entry: link to Helper (changed) has REVIEW_CHANGED_BG; link to Quiet (unchanged) does not.
    // Move cursor off step 1 so `helper` is not highlighted by the link cursor, or move link to `quiet` first.
    app.handle(Input::NextLink); // highlight moves from `helper` to `quiet`
    let entry_buf = render(&app, Theme { color: true });
    let helper_pos = find_cell(&entry_buf, "helper").expect("helper link");
    assert_eq!(entry_buf[helper_pos].bg, REVIEW_CHANGED_BG);

    // Move link highlight back to `helper` so `quiet` is unhighlighted.
    app.handle(Input::PrevLink);
    let entry_buf2 = render(&app, Theme { color: true });
    let quiet_pos = find_cell(&entry_buf2, "quiet").expect("quiet link");
    assert_ne!(entry_buf2[quiet_pos].bg, REVIEW_CHANGED_BG);

    // Open Helper -> open Fresh (added page): shows `added` tag and no REVIEW_ADDED_BG cells.
    app.handle(Input::Open);
    assert_eq!(app.target(), &Target::Procedure("a/helper".to_string()));
    app.handle(Input::Open);
    assert_eq!(app.target(), &Target::Procedure("a/fresh".to_string()));
    let fresh_buf = render(&app, Theme { color: true });
    let fresh_text = buffer_text(&fresh_buf);
    assert!(fresh_text.contains("added"), "{fresh_text}");
    let fresh_step_pos = find_cell(&fresh_buf, "Fresh step.").expect("fresh step");
    assert_ne!(fresh_buf[fresh_step_pos].bg, REVIEW_ADDED_BG);
}

#[test]
fn review_screen_shows_deep_root_inline_location_also_uses_and_plural_code_only() {
    let alpha_before = "\
# Alpha

Alpha holds Entry A, Deep, One, and Two.

## Entry A

When A, go.

1. Call [deep](a/deep).

## Deep

Old deep.

1. Run old.

## One

Static one.

## Two

Static two.
";
    let alpha_after = "\
# Alpha

Alpha holds Entry A, Deep, One, and Two.

## Entry A

When A, go.

1. Call [deep](a/deep).

## Deep

New deep.

1. Run new.

## One

Static one.

## Two

Static two.
";
    let beta_md = "\
# Beta

Beta holds Entry B.

## Entry B

When B, go.

1. Also call [deep](a/deep).
";
    let (beta_b, _) = read_area(".rosetta/areas/beta.md", "beta", beta_md);
    let mut before = map_from(alpha_before);
    before.areas.push(beta_b.unwrap());
    let (beta_a, _) = read_area(".rosetta/areas/beta.md", "beta", beta_md);
    let mut after = map_from(alpha_after);
    after.areas.push(beta_a.unwrap());

    let mut before_anchors = Anchors::default();
    before_anchors.procedures.insert(
        "a/one".to_string(),
        vec![Source {
            path: "src/one.rs".to_string(),
            span: LineSpan::new(1, 2).unwrap(),
            sha256: "old1".to_string(),
        }],
    );
    before_anchors.procedures.insert(
        "a/two".to_string(),
        vec![Source {
            path: "src/two.rs".to_string(),
            span: LineSpan::new(1, 2).unwrap(),
            sha256: "old2".to_string(),
        }],
    );

    let mut passing = snapshot_from(after, true);
    passing.anchors.procedures.insert(
        "a/one".to_string(),
        vec![Source {
            path: "src/one.rs".to_string(),
            span: LineSpan::new(1, 2).unwrap(),
            sha256: "new1".to_string(),
        }],
    );
    passing.anchors.procedures.insert(
        "a/two".to_string(),
        vec![Source {
            path: "src/two.rs".to_string(),
            span: LineSpan::new(1, 2).unwrap(),
            sha256: "new2".to_string(),
        }],
    );

    let review = Review::new(
        "main".to_string(),
        "working tree".to_string(),
        before,
        before_anchors,
    );
    let app = App::new_review(passing, review);

    let buf = render(&app, Theme { color: true });
    let text = buffer_text(&buf);
    assert!(
        !text.contains("Also uses changed pages:"),
        "scope/also-uses lines should not be shown:\n{text}"
    );
    assert!(
        text.contains("Deep  in Alpha › Entry A"),
        "expected inline location on deep changed row in:\n{text}"
    );
    assert!(
        text.contains("1 changed page"),
        "expected 1 changed page on bar:\n{text}"
    );
    assert!(
        text.contains("2 other pages had code edits that do not change what they do."),
        "expected plural code-only count in:\n{text}"
    );
}

#[test]
fn home_page_lists_shared_and_deep_changed_pages_opens_by_canonical_path_and_marks_links() {
    let before = map_from(
        "\
# Area

Holds Entry, Parent, and Shared.

## Entry

When started, go.

1. Call [parent](a/parent).

## Parent

Runs helpers.

1. Call [shared](a/shared).

## Shared

Old shared.

1. Old step.
",
    );
    let after = map_from(
        "\
# Area

Holds Entry, Parent, Shared, and Added.

## Entry

When started, go.

1. Call [parent](a/parent).

## Parent

Runs helpers.

1. Call [shared](a/shared).
2. Call [added](a/added).

## Shared

New shared.

1. New step.

## Added

Brand new.

1. Fresh.
",
    );
    let review = Review::new(
        "main".to_string(),
        "working tree".to_string(),
        before,
        Anchors::default(),
    );
    let mut app = App::new_review(snapshot_from(after, true), review);

    let buf = render(&app, Theme { color: true });
    let text = buffer_text(&buf);
    assert!(text.contains("Parent  in Area › Entry"), "{text}");
    assert!(text.contains("Shared  in Area › Entry › Parent"), "{text}");
    assert!(
        !text.contains("Added  in"),
        "added page has no row:\n{text}"
    );
    assert!(text.contains("2 changed pages"), "{text}");

    // L opens Parent by its canonical path: Review -> Area -> Entry -> Parent.
    app.handle(Input::Open);
    assert_eq!(app.target(), &Target::Procedure("a/parent".to_string()));
    assert_eq!(
        app.path().iter().map(|f| &f.target).collect::<Vec<_>>(),
        vec![
            &Target::Review,
            &Target::Area("a".to_string()),
            &Target::Procedure("a/entry".to_string()),
            &Target::Procedure("a/parent".to_string()),
        ]
    );

    // On Parent, the link to `added` has REVIEW_ADDED_BG; move cursor to step 2 so `shared` is not highlighted and has REVIEW_CHANGED_BG.
    let parent_buf = render(&app, Theme { color: true });
    let (ax, ay) = find_cell(&parent_buf, "added").expect("added link rendered");
    assert_eq!(parent_buf[(ax, ay)].bg, REVIEW_ADDED_BG);
    app.handle(Input::Down);
    let parent_buf = render(&app, Theme { color: true });
    let (sx, sy) = find_cell(&parent_buf, "shared").expect("shared link rendered");
    assert_eq!(parent_buf[(sx, sy)].bg, REVIEW_CHANGED_BG);
}

#[test]
fn picker_filters_and_submits_staged_branch_or_typed_query() {
    let before = map_from(BEFORE_MD);
    let snap = snapshot_from(before, true);
    let mut app = App::new(snap);
    assert_eq!(app.handle(Input::OpenPicker), Action::OpenPicker);

    app.open_picker(Vec::new(), false);
    assert_eq!(app.handle(Input::Confirm), Action::Continue);

    app.open_picker(
        vec![
            PickerEntry::staged(),
            PickerEntry {
                label: "feature".to_string(),
                query: "feature".to_string(),
                detail: "2026-12-16  Add feature".to_string(),
            },
            PickerEntry {
                label: "bugfix".to_string(),
                query: "bugfix".to_string(),
                detail: "2026-12-15  Fix bug".to_string(),
            },
        ],
        false,
    );
    assert!(matches!(app.mode(), Mode::Picker(_)));

    // Enter on first entry (staged) returns Begin(STAGED_QUERY).
    assert_eq!(
        app.handle(Input::Confirm),
        Action::Begin(PickerEntry::STAGED_QUERY.to_string())
    );

    // Down to branch and Enter returns its name.
    assert_eq!(app.handle(Input::Down), Action::Continue);
    assert_eq!(
        app.handle(Input::Confirm),
        Action::Begin("feature".to_string())
    );

    // Typing filters case-insensitively.
    assert_eq!(app.handle(Input::Char('B')), Action::Continue);
    assert_eq!(app.handle(Input::Char('u')), Action::Continue);
    if let Mode::Picker(picker) = app.mode() {
        let labels: Vec<&str> = picker.visible().iter().map(|e| e.label.as_str()).collect();
        assert_eq!(labels, vec!["bugfix"]);
    } else {
        panic!("expected picker mode");
    }
    assert_eq!(
        app.handle(Input::Confirm),
        Action::Begin("bugfix".to_string())
    );

    // Typing a query with no match submits the typed text.
    assert_eq!(app.handle(Input::Backspace), Action::Continue);
    assert_eq!(app.handle(Input::Backspace), Action::Continue);
    for ch in "#42".chars() {
        app.handle(Input::Char(ch));
    }
    assert_eq!(app.handle(Input::Confirm), Action::Begin("#42".to_string()));

    // picker_message keeps the picker open and displays the line.
    app.picker_message("Pull request 42 is not on this machine.");
    match app.mode() {
        Mode::Picker(picker) => {
            assert_eq!(
                picker.message.as_deref(),
                Some("Pull request 42 is not on this machine.")
            );
        }
        other => panic!("expected picker to stay open, got {other:?}"),
    }

    // Esc closes the picker.
    assert_eq!(app.handle(Input::Cancel), Action::Continue);
    assert_eq!(app.mode(), &Mode::Browse);
}

#[test]
fn start_review_and_leave_review_transition_target_and_keys() {
    let before = map_from(BEFORE_MD);
    let work = snapshot_from(before.clone(), true);
    let repo_snap = snapshot_from(before.clone(), true);
    let mut app = App::new(repo_snap.clone());
    app.open_picker(vec![PickerEntry::staged()], false);

    let review = Review::new(
        "main".to_string(),
        "feature".to_string(),
        before,
        Anchors::default(),
    );
    assert_eq!(review.branch(), "main");
    assert_eq!(review.change(), "feature");

    app.start_review(review, work);
    assert_eq!(app.target(), &Target::Review);
    assert_eq!(app.mode(), &Mode::Browse);
    assert!(app.review().is_some());

    // r does nothing inside a review; Esc returns LeaveReview.
    assert_eq!(app.handle(Input::OpenPicker), Action::Continue);
    assert_eq!(app.handle(Input::Cancel), Action::LeaveReview);

    app.leave_review(repo_snap);
    assert_eq!(app.target(), &Target::System);
    assert!(app.review().is_none());
}

#[test]
fn picker_and_empty_comparison_render_at_120x40() {
    let before = map_from(BEFORE_MD);
    let snap = snapshot_from(before.clone(), true);
    let mut app = App::new(snap.clone());
    app.open_picker(
        vec![
            PickerEntry::staged(),
            PickerEntry {
                label: "feature".to_string(),
                query: "feature".to_string(),
                detail: "2026-12-16  Add feature".to_string(),
            },
        ],
        false,
    );
    app.picker_message("Your map does not match your current commit in 1 pages.");

    let buf = render(&app, Theme { color: true });
    let text = buffer_text(&buf);
    assert!(text.contains(" review "), "{text}");
    assert!(text.contains("Staged changes"), "{text}");
    assert!(text.contains("feature  2026-12-16  Add feature"), "{text}");
    assert!(
        text.contains("Your map does not match your current commit in 1 pages."),
        "{text}"
    );

    // Filter to no match shows "Enter reviews <query>".
    for ch in "v2".chars() {
        app.handle(Input::Char(ch));
    }
    let filtered_buf = render(&app, Theme { color: true });
    let filtered_text = buffer_text(&filtered_buf);
    assert!(
        filtered_text.contains("Enter reviews v2"),
        "{filtered_text}"
    );

    // Empty comparison shows the unchanged-meaning line and "<branch> + <change>".
    let review = Review::new(
        "main".to_string(),
        "feature".to_string(),
        before,
        Anchors::default(),
    );
    app.start_review(review, snap);
    let rev_buf = render(&app, Theme { color: true });
    let rev_text = buffer_text(&rev_buf);
    assert!(rev_text.contains("main + feature"), "{rev_text}");
    assert!(
        rev_text.contains("This change does not change what any page says."),
        "{rev_text}"
    );
}

#[test]
fn review_holds_flags_and_toggles_change_version_only_when_differs() {
    let before = map_from(BEFORE_MD);
    let change_map = before.clone();
    let review = Review::new(
        "main".to_string(),
        "feature".to_string(),
        before.clone(),
        Anchors::default(),
    )
    .with_change_map(
        ChangeMapState::Differs,
        Some((change_map, Anchors::default())),
        vec!["a/entry".to_string()],
    );

    // Waiting snapshot: comparison not ready yet, no flags, checking() is false.
    let waiting = snapshot_from(before.clone(), false);
    let mut app = App::new_review(waiting, review);
    assert_eq!(app.review().unwrap().flag_count(), 0);
    assert!(!app.review().unwrap().checking());

    // Passing snapshot: comparison ready, mechanical flags computed, checking() is true.
    let after = snapshot_from(map_from(AFTER_MD), true);
    app.reload(after, Instant::now());
    let rev = app.review().unwrap();
    assert!(rev.checking());
    assert!(rev.flag_count() >= 1);
    assert!(!rev.flags_of("a/entry").is_empty());

    // set_check adds meaning flags and clears checking().
    app.set_review_check(Some(vec![Flag {
        id: "a/entry".to_string(),
        text: "The change's map says: It differs.".to_string(),
    }]));
    let rev = app.review().unwrap();
    assert!(!rev.checking());
    assert!(rev
        .flags_of("a/entry")
        .iter()
        .any(|f| f.text == "The change's map says: It differs."));

    // `p` toggles showing_change_version when Differs.
    assert!(!rev.showing_change_version());
    app.handle(Input::ToggleChangeVersion);
    assert!(app.review().unwrap().showing_change_version());
    app.handle(Input::ToggleChangeVersion);
    assert!(!app.review().unwrap().showing_change_version());

    // `p` does not toggle when Same or None.
    let same_review = Review::new(
        "main".to_string(),
        "feature".to_string(),
        before.clone(),
        Anchors::default(),
    )
    .with_change_map(ChangeMapState::Same, None, Vec::new());
    let mut same_app = App::new_review(snapshot_from(before, true), same_review);
    same_app.handle(Input::ToggleChangeVersion);
    assert!(!same_app.review().unwrap().showing_change_version());
}

#[test]
fn change_map_flags_and_states_render_at_120x40() {
    let before = map_from(
        "\
# Area

Holds Entry and Other.

## Entry

Old entry.

1. Call [other](a/other).

## Other

Other summary.

1. Other step.
",
    );
    let after = map_from(
        "\
# Area

Holds Entry and Other.

## Entry

New entry.

1. Call [other](a/other).

## Other

Other summary.

1. Other step.
",
    );
    let change = map_from(
        "\
# Area

Holds Entry and Other.

## Entry

Author entry.

1. Call [other](a/other).

## Other

Author rewrote other.

1. Other step.
",
    );

    let before_a = Anchors {
        procedures: [
            (
                "a/entry".to_string(),
                vec![Source {
                    path: "src/lib.rs".to_string(),
                    span: LineSpan::new(1, 3).unwrap(),
                    sha256: "e1".to_string(),
                }],
            ),
            (
                "a/other".to_string(),
                vec![Source {
                    path: "src/lib.rs".to_string(),
                    span: LineSpan::new(4, 6).unwrap(),
                    sha256: "o1".to_string(),
                }],
            ),
        ]
        .into_iter()
        .collect(),
    };
    let mut after_snap = snapshot_from(after, true);
    after_snap.anchors = Anchors {
        procedures: [
            (
                "a/entry".to_string(),
                vec![Source {
                    path: "src/lib.rs".to_string(),
                    span: LineSpan::new(1, 3).unwrap(),
                    sha256: "e2".to_string(),
                }],
            ),
            (
                "a/other".to_string(),
                vec![Source {
                    path: "src/lib.rs".to_string(),
                    span: LineSpan::new(4, 6).unwrap(),
                    sha256: "o2".to_string(),
                }],
            ),
        ]
        .into_iter()
        .collect(),
    };

    let review = Review::new(
        "main".to_string(),
        "feature".to_string(),
        before.clone(),
        before_a,
    )
    .with_change_map(
        ChangeMapState::Differs,
        Some((change, Anchors::default())),
        vec!["a/entry".to_string()],
    );
    let mut app = App::new_review(after_snap, review);

    // Before set_check: Checking the change's map, 1 mechanical flag, also-rewrites, ⚑ in row and preview.
    let buf = render(&app, Theme { color: true });
    let text = buffer_text(&buf);
    assert!(text.contains("Checking the change's map"), "{text}");
    assert!(
        text.contains("⚑ The change's map does not match its code here."),
        "{text}"
    );
    assert!(
        text.contains("The change's map also flags: Other"),
        "{text}"
    );
    assert!(text.contains("1 changed page · 2 flags"), "{text}");

    // NO_COLOR uses [!] on the list row and [changed] in the preview.
    let nc_buf = render(&app, Theme { color: false });
    let nc_text = buffer_text(&nc_buf);
    assert!(nc_text.contains("[!]"), "{nc_text}");
    assert!(nc_text.contains("[changed]"), "{nc_text}");

    // After set_check: Checking disappears, meaning flag is added, count is 3 flags.
    app.set_review_check(Some(vec![Flag {
        id: "a/entry".to_string(),
        text: "The change's map says: Different meaning.".to_string(),
    }]));
    let checked_buf = render(&app, Theme { color: true });
    let checked_text = buffer_text(&checked_buf);
    assert!(
        !checked_text.contains("Checking the change's map"),
        "{checked_text}"
    );
    assert!(
        checked_text.contains("⚑ The change's map says: Different meaning."),
        "{checked_text}"
    );
    assert!(
        checked_text.contains("1 changed page · 3 flags"),
        "{checked_text}"
    );

    // Toggle `p` shows The change's map and Author entry.
    app.handle(Input::ToggleChangeVersion);
    let p_buf = render(&app, Theme { color: true });
    let p_text = buffer_text(&p_buf);
    assert!(p_text.contains("The change's map"), "{p_text}");
    assert!(p_text.contains("Author entry."), "{p_text}");

    // Same state shows "The change did not update the map."
    let same_review = Review::new(
        "main".to_string(),
        "feature".to_string(),
        before.clone(),
        Anchors::default(),
    )
    .with_change_map(ChangeMapState::Same, None, Vec::new());
    let same_app = App::new_review(snapshot_from(before, true), same_review);
    let same_buf = render(&same_app, Theme { color: true });
    let same_text = buffer_text(&same_buf);
    assert!(
        same_text.contains("The change did not update the map."),
        "{same_text}"
    );
}

#[test]
fn review_waiting_screen_shows_checklist_progress() {
    let md_start = "\
# Area

Holds First, Second, and Third.

## First

When started, go.

1. Run [second](a/second).
2. Run [third](a/third).

## Second

Second old.

1. Step two.

## Third

Third old.

1. Step three.
";
    let md_mid = "\
# Area

Holds First, Second, and Third.

## First

When started, go.

1. Run [second](a/second).
2. Run [third](a/third).

## Second

Second rewritten.

1. Step two.

## Third

Third old.

1. Step three.
";
    let before = map_from(md_start);
    let mut snap1 = snapshot_from(map_from(md_start), false);
    for proc in &mut snap1.report.procedures {
        proc.status = Status::Stale;
    }
    let review = Review::new(
        "main".to_string(),
        "feature".to_string(),
        before,
        Anchors::default(),
    );
    let mut app = App::new_review(snap1, review);

    let buf1 = render(&app, Theme { color: true });
    let text1 = buffer_text(&buf1);
    assert!(
        text1.contains("Your agent is preparing the review"),
        "{text1}"
    );
    assert!(text1.contains("0 of 3 pages done"), "{text1}");
    assert_eq!(text1.matches("waiting").count(), 3, "{text1}");
    let bar1 = text1
        .lines()
        .nth(usize::from(buf1.area.height - 1))
        .unwrap_or("");
    assert!(bar1.contains("0 of 3 pages done"), "{bar1}");
    assert!(!bar1.contains("matches the code"), "{bar1}");

    let mut snap2 = snapshot_from(map_from(md_mid), false);
    for proc in &mut snap2.report.procedures {
        proc.status = if proc.id == "a/first" {
            Status::Fresh
        } else {
            Status::Stale
        };
    }
    app.reload(snap2, Instant::now());

    let buf2 = render(&app, Theme { color: true });
    let text2 = buffer_text(&buf2);
    assert!(text2.contains("1 of 3 pages done"), "{text2}");
    assert!(text2.contains("First  done"), "{text2}");
    assert!(text2.contains("Second  being rewritten"), "{text2}");
    assert!(text2.contains("Third  waiting"), "{text2}");
    let bar2 = text2
        .lines()
        .nth(usize::from(buf2.area.height - 1))
        .unwrap_or("");
    assert!(bar2.contains("1 of 3 pages done"), "{bar2}");
    assert!(!bar2.contains("matches the code"), "{bar2}");
}

#[test]
fn picker_lists_staged_only_and_shows_hint_when_nothing_staged() {
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path();
    let run_git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}");
    };
    run_git(&["init", "-b", "main"]);
    run_git(&["config", "user.email", "test@example.com"]);
    run_git(&["config", "user.name", "Test"]);
    std::fs::write(root.join("a.txt"), b"v1\n").unwrap();
    run_git(&["add", "a.txt"]);
    run_git(&["commit", "-m", "init"]);

    let git = rosetta::review::Git::new(root);
    let map = map_from("# A\n\nArea.\n\n## E\n\nWhen started, runs.\n\n1. Do.\n");
    let hint = "Nothing is staged. Stage the changes you want reviewed with git add.";

    // Nothing changed: no Staged changes, no hint.
    let (entries, nothing_staged) = rosetta::tui::load_picker_entries(&git).unwrap();
    assert!(entries.is_empty());
    assert!(!nothing_staged);
    let mut app = App::new(snapshot_from(map.clone(), false));
    app.open_picker(entries, nothing_staged);
    let text = buffer_text(&render(&app, Theme { color: true }));
    assert!(!text.contains("Staged changes"), "{text}");
    assert!(!text.contains(hint), "{text}");

    // Unstaged edit only: no Staged changes, hint shown in rendered picker.
    std::fs::write(root.join("a.txt"), b"v2\n").unwrap();
    let (entries, nothing_staged) = rosetta::tui::load_picker_entries(&git).unwrap();
    assert!(entries.is_empty());
    assert!(nothing_staged);
    app.open_picker(entries, nothing_staged);
    let text = buffer_text(&render(&app, Theme { color: true }));
    assert!(!text.contains("Staged changes"), "{text}");
    assert!(text.contains(hint), "{text}");

    // Staged edit: Staged changes first, no hint.
    run_git(&["add", "a.txt"]);
    let (entries, nothing_staged) = rosetta::tui::load_picker_entries(&git).unwrap();
    let labels: Vec<&str> = entries.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(labels, vec!["Staged changes"]);
    assert_eq!(entries[0].query, PickerEntry::STAGED_QUERY);
    assert!(!nothing_staged);
    app.open_picker(entries, nothing_staged);
    let text = buffer_text(&render(&app, Theme { color: true }));
    assert!(text.contains("Staged changes"), "{text}");
    assert!(!text.contains(hint), "{text}");

    // Further unstaged edit on top: still only Staged changes, no hint.
    std::fs::write(root.join("a.txt"), b"v3\n").unwrap();
    let (entries, nothing_staged) = rosetta::tui::load_picker_entries(&git).unwrap();
    let labels: Vec<&str> = entries.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(labels, vec!["Staged changes"]);
    assert!(!nothing_staged);
    app.open_picker(entries, nothing_staged);
    let text = buffer_text(&render(&app, Theme { color: true }));
    assert!(text.contains("Staged changes"), "{text}");
    assert!(!text.contains(hint), "{text}");
}

#[test]
fn written_corrections_drive_title_and_preview_with_fallback() {
    let before = map_from(
        "# Core\n\nCore.\n\n## Run\n\nWhen started, runs.\n\n1. Load the input from disk.\n",
    );
    let after = map_from(
        "# Core\n\nCore.\n\n## Run\n\nWhen started, runs.\n\n1. Load the input from memory.\n",
    );
    let before_anchors = Anchors::default();
    let after_anchors = Anchors::default();

    let review = Review::new("main".into(), "feature".into(), before, before_anchors);
    let mut snap = snapshot_from(after, true);
    snap.anchors = after_anchors;

    let mut app = App::new(snap.clone());
    app.start_review(review, snap);

    let initial = buffer_text(&render(&app, Theme { color: false }));
    assert!(initial.contains("Writing corrections"));
    assert!(initial.contains("from [-disk.-] {+memory.+}"));

    let mut good = std::collections::HashMap::new();
    good.insert(
        "a/run".to_string(),
        "When started, runs.\n\n1. Load the input [-from disk.-] {+from memory.+}".to_string(),
    );
    app.set_review_written(Some(good));
    let with_good = buffer_text(&render(&app, Theme { color: false }));
    assert!(!with_good.contains("Writing corrections"));
    assert!(with_good.contains("[-from disk.-] {+from memory.+}"));

    let mut bad = std::collections::HashMap::new();
    bad.insert(
        "a/run".to_string(),
        "When started, runs.\n\n1. Load the input [-from-] {+from memory.+}".to_string(),
    );
    app.set_review_written(Some(bad));
    let with_bad = buffer_text(&render(&app, Theme { color: false }));
    assert!(!with_bad.contains("Writing corrections"));
    assert!(with_bad.contains("from [-disk.-] {+memory.+}"));
}

#[test]
fn picker_outside_git_or_without_commits_shows_plain_sentence() {
    let map = map_from("# A\n\nArea.\n\n## E\n\nWhen started, runs.\n\n1. Do.\n");

    let plain = tempfile::TempDir::new().unwrap();
    let err = rosetta::tui::load_picker_entries(&rosetta::review::Git::new(plain.path()))
        .unwrap_err()
        .to_string();
    assert_eq!(
        err,
        "Review needs a git repository. Run git init and commit your code first."
    );
    let mut app = App::new(snapshot_from(map.clone(), false));
    app.open_picker(Vec::new(), false);
    app.picker_message(err.clone());
    let text = buffer_text(&render(&app, Theme { color: true }));
    assert!(text.contains(&err), "{text}");

    let empty_repo = tempfile::TempDir::new().unwrap();
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(empty_repo.path())
        .arg("init")
        .status()
        .unwrap();
    assert!(status.success());
    let err = rosetta::tui::load_picker_entries(&rosetta::review::Git::new(empty_repo.path()))
        .unwrap_err()
        .to_string();
    assert_eq!(
        err,
        "Review compares a change with your last commit. Commit your code first."
    );
    app.open_picker(Vec::new(), false);
    app.picker_message(err.clone());
    let text = buffer_text(&render(&app, Theme { color: true }));
    assert!(text.contains(&err), "{text}");
}

fn render_at(app: &App, theme: Theme, width: u16, height: u16) -> Buffer {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| draw(frame, app, theme))
        .expect("draw succeeds");
    terminal.backend().buffer().clone()
}

fn assert_review_help_color(buf: &Buffer) {
    let text = buffer_text(buf);
    assert!(
        text.contains("p           show the change's own version of the page"),
        "{text}"
    );
    for absent in [
        "review a change",
        "✓ up to date",
        "broken",
        "new in this change",
        "gone in this change",
        "leads to a page that changed",
        "the change's own map disagrees",
    ] {
        assert!(
            !text.contains(absent),
            "{absent:?} should be absent:\n{text}"
        );
    }
    assert!(text.contains("data"), "data missing:\n{text}");

    let (ax, ay) = find_cell(buf, "added").expect("added line");
    assert_eq!(buf[(ax, ay)].bg, REVIEW_ADDED_BG);
    assert_eq!(buf[(ax + "added".len() as u16, ay)].bg, Color::Reset);

    let (rx, ry) = find_cell(buf, "removed").expect("removed line");
    assert_eq!(buf[(rx, ry)].bg, REVIEW_REMOVED_BG);
    assert!(buf[(rx, ry)].modifier.contains(Modifier::CROSSED_OUT));
    assert_eq!(buf[(rx + "removed".len() as u16, ry)].bg, Color::Reset);

    let (lx, ly) = find_cell(buf, "leads to a change").expect("link line");
    assert_eq!(buf[(lx, ly)].bg, REVIEW_CHANGED_BG);
    assert_eq!(Some(buf[(lx, ly)].fg), color(Role::Link));
    assert_eq!(
        buf[(lx + "leads to a change".len() as u16, ly)].bg,
        Color::Reset
    );

    let (fx, fy) = find_cell(buf, "⚑ the change's map disagrees").expect("flag line");
    assert_eq!(buf[(fx, fy)].fg, REVIEW_CHANGED_FG);
    assert_eq!(buf[(fx + 2, fy)].fg, REVIEW_CHANGED_FG);
}

#[test]
fn review_help_explains_marks_at_80x24_and_restores_on_leave() {
    let before = map_from(BEFORE_MD);
    let after = snapshot_from(map_from(AFTER_MD), true);
    let review = Review::new(
        "main".to_string(),
        "feature".to_string(),
        before.clone(),
        Anchors::default(),
    );
    let mut app = App::new_review(after, review);

    app.handle(Input::ToggleHelp);
    assert_review_help_color(&render_at(&app, Theme { color: true }, 80, 24));

    app.handle(Input::ToggleHelp);
    app.handle(Input::Open);
    assert!(matches!(app.target(), Target::Procedure(_)));
    app.handle(Input::ToggleHelp);
    assert_review_help_color(&render_at(&app, Theme { color: true }, 80, 24));

    let no_color = buffer_text(&render_at(&app, Theme { color: false }, 80, 24));
    for expected in [
        "{+added+}",
        "[-removed-]",
        "[!] the change's map disagrees",
        "data",
    ] {
        assert!(
            no_color.contains(expected),
            "{expected:?} missing:\n{no_color}"
        );
    }
    for absent in [
        "leads to a change",
        "new in this change",
        "gone in this change",
        "leads to a page that changed",
        "the change's own map disagrees",
    ] {
        assert!(
            !no_color.contains(absent),
            "{absent:?} should be absent without color:\n{no_color}"
        );
    }

    app.leave_review(snapshot_from(before, true));
    app.handle(Input::ToggleHelp);
    let normal = buffer_text(&render_at(&app, Theme { color: true }, 80, 24));
    for expected in [
        "r           review a change",
        "✓ up to date",
        "~ out of date",
        "✗ broken",
    ] {
        assert!(normal.contains(expected), "{expected:?} missing:\n{normal}");
    }
}

#[test]
fn review_waiting_screen_wraps_title_and_branch_beside_rose_at_80x24() {
    let md = "\
# Area

Holds First.

## First

When first, runs.

1. Do one.
";
    let before = map_from(md);
    let mut snap = snapshot_from(map_from(md), false);
    for proc in &mut snap.report.procedures {
        proc.status = Status::Stale;
    }
    let branch = "feature-branch-for-wrapping-tests";
    let change = "main";
    assert_eq!(format!("{branch} + {change}").len(), 40);
    let review = Review::new(
        branch.to_string(),
        change.to_string(),
        before,
        Anchors::default(),
    );
    let app = App::new_review(snap, review);
    let buf = render_at(&app, Theme { color: true }, 80, 24);
    let col: Vec<String> = (0..24)
        .map(|y| {
            (46..80)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect();
    let title_row = col
        .iter()
        .position(|line| line == "Your agent is preparing the")
        .expect("wrapped review waiting title first row missing");
    assert_eq!(col[title_row + 1], "review");
    assert_eq!(col[title_row + 2], "feature-branch-for-wrapping-test");
    assert_eq!(col[title_row + 3], "s + main");
    assert_eq!(col[title_row + 4], "");
    assert_eq!(col[title_row + 5], "0 of 1 pages done");
    assert_eq!(col[title_row + 6], "First  waiting");
}
