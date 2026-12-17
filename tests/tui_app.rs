use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use rosetta::anchor::{Anchors, Coverage, ProcedureCheck, Report, Status};
use rosetta::map::read::{read_area, read_system};
use rosetta::map::{Area, Map};
use rosetta::tui::app::{
    Action, App, HelpState, Input, MapState, Mode, Paste, Prompt, MAP_PROMPT, UPDATE_PROMPT,
};
use rosetta::tui::finder::FinderMode;
use rosetta::tui::load::{load, Snapshot};
use rosetta::tui::view::{rollup, ItemKind, Target, View};
use tempfile::TempDir;

const A: &str = "# Alpha\n\nAlpha holds the Sub area and the E1 flow.\n\n## E1 flow\n\nWhen `e1()` runs, runs the main path.\n\n1. Start it.\n2. [Run the shared part](a/shared-part) twice.\n3. Branch out:\n   1. [Check the quota](a/quota-check) first.\n   2. Log it.\n4. Finish.\n\n## E2 flow\n\nWhen `e2()` runs, runs the side path.\n\n1. [Run the shared part](a/shared-part) once.\n2. Stop.\n\n## Shared part\n\nShared by both flows.\n\n1. Go on.\n2. [Return to the start](a/e1-flow) again.\n\n## Quota check\n\nCounts the quota.\n\n1. Count it.\n";
const SUB: &str =
    "# Sub\n\nInner.\n\n## Sub entry\n\nWhen `sub()` is called, enters the sub area.\n\n1. Do it.\n";
const ZED: &str = "# Zed\n\nLast.\n\n## Lone\n\nWhen `lone()` runs, runs alone.\n\n1. Do it.\n";

const E1: &str = "a/e1-flow";
const E2: &str = "a/e2-flow";
const P: &str = "a/shared-part";
const Q: &str = "a/quota-check";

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

fn snapshot_of(areas: Vec<Area>, procedures: Vec<ProcedureCheck>) -> Snapshot {
    let (system, _) = read_system(".rosetta/system.md", "# Shop\n\nSells things.\n");
    Snapshot {
        map: Map {
            system,
            areas,
            data: Vec::new(),
            swarm: None,
            problems: Vec::new(),
        },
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

/// System: Alpha (Sub, E1 flow, E2 flow) and Zed. E1 links to P and Q, P links back to E1,
/// and E2 links to P. Every procedure is fresh except those in `own`.
fn fixture(own: &[(&str, Status)]) -> Snapshot {
    let mut alpha = area("a", A);
    alpha.areas.push(area("a/sub", SUB));
    let status_of = |id: &str| {
        own.iter()
            .find(|(own_id, _)| *own_id == id)
            .map_or(Status::Fresh, |(_, status)| *status)
    };
    let procedures = [E1, E2, P, Q, "a/sub/sub-entry", "zed/lone"]
        .into_iter()
        .map(|id| check(id, status_of(id)))
        .collect();
    snapshot_of(vec![alpha, area("zed", ZED)], procedures)
}

fn app_with(own: &[(&str, Status)]) -> App {
    App::new(fixture(own))
}

fn app() -> App {
    app_with(&[])
}

fn press(app: &mut App, inputs: &[Input]) {
    for input in inputs {
        assert_eq!(app.handle(*input), Action::Continue);
    }
}

fn type_text(app: &mut App, text: &str) {
    for character in text.chars() {
        app.handle(Input::Char(character));
    }
}

fn search(app: &mut App, text: &str) {
    press(app, &[Input::StartSearch]);
    type_text(app, text);
    press(app, &[Input::Confirm]);
}

const OPEN: Input = Input::Open;
const DOWN: Input = Input::Down;

/// System, Alpha, E1 flow.
fn at_e1() -> App {
    let mut app = app();
    press(&mut app, &[OPEN, DOWN, OPEN]);
    app
}

fn procedure(id: &str) -> Target {
    Target::Procedure(id.to_string())
}

fn area_target(id: &str) -> Target {
    Target::Area(id.to_string())
}

fn targets(app: &App) -> Vec<Target> {
    app.path()
        .iter()
        .map(|frame| frame.target.clone())
        .collect()
}

fn write(dir: &Path, relative: &str, content: &str) {
    let path = dir.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

#[test]
fn starts_at_the_system() {
    let app = app();
    assert_eq!(targets(&app), [Target::System]);
    assert_eq!(app.cursor(), 0);
    assert_eq!(app.mode(), &Mode::Browse);
    assert!(!app.drift_only());
}

#[test]
fn system_items_are_its_areas() {
    let snapshot = fixture(&[]);
    let rollup = rollup(&snapshot);
    let view = View::new(&snapshot, &rollup);
    let items = view.items(&Target::System, false);
    let opens: Vec<_> = items.iter().map(|item| item.opens(0).cloned()).collect();
    assert_eq!(opens, [Some(area_target("a")), Some(area_target("zed"))]);
}

#[test]
fn area_items_are_sub_areas_then_entry_points() {
    let snapshot = fixture(&[]);
    let rollup = rollup(&snapshot);
    let view = View::new(&snapshot, &rollup);
    let items = view.items(&area_target("a"), false);
    let opens: Vec<_> = items.iter().map(|item| item.opens(0).cloned()).collect();
    assert_eq!(
        opens,
        [
            Some(area_target("a/sub")),
            Some(procedure(E1)),
            Some(procedure(E2)),
        ]
    );
}

#[test]
fn procedure_items_are_every_step_numbered_by_path() {
    let snapshot = fixture(&[]);
    let rollup = rollup(&snapshot);
    let view = View::new(&snapshot, &rollup);
    let items = view.items(&procedure(E1), false);
    let numbers: Vec<String> = items
        .iter()
        .map(|item| match &item.kind {
            ItemKind::Step { number, .. } => number.clone(),
            _ => panic!("a procedure holds steps"),
        })
        .collect();
    assert_eq!(numbers, ["1", "2", "3", "3.1", "3.2", "4"]);
    let opens: Vec<_> = items.iter().map(|item| item.opens(0).cloned()).collect();
    assert_eq!(
        opens,
        [
            None,
            Some(procedure(P)),
            None,
            Some(procedure(Q)),
            None,
            None
        ]
    );
    assert_eq!(items[0].links.len(), 0);
    assert_eq!(items[1].links[0].status, Some(Status::Fresh));
}

#[test]
fn step_linking_to_a_missing_procedure_does_not_open() {
    let mut snapshot = fixture(&[]);
    snapshot.map.areas[0].procedures.retain(|p| p.id != P);
    let rollup = rollup(&snapshot);
    let view = View::new(&snapshot, &rollup);
    let items = view.items(&procedure(E1), false);
    assert!(items[1].links.is_empty());
    assert!(matches!(&items[1].kind, ItemKind::Step { .. }));
}

#[test]
fn cursor_stops_at_both_ends() {
    let mut app = app();
    press(&mut app, &[Input::Up]);
    assert_eq!(app.cursor(), 0);
    press(&mut app, &[DOWN, DOWN, DOWN]);
    assert_eq!(app.cursor(), 1);
    press(&mut app, &[Input::Up, Input::Up]);
    assert_eq!(app.cursor(), 0);
}

#[test]
fn open_on_an_area_pushes_it() {
    let mut app = app();
    press(&mut app, &[OPEN]);
    assert_eq!(targets(&app), [Target::System, area_target("a")]);
    assert_eq!(app.cursor(), 0);
}

#[test]
fn open_on_an_entry_point_pushes_it() {
    let app = at_e1();
    assert_eq!(
        targets(&app),
        [Target::System, area_target("a"), procedure(E1)]
    );
}

#[test]
fn open_on_a_linked_step_opens_target() {
    let mut app = at_e1();
    press(&mut app, &[DOWN, OPEN]);
    assert_eq!(app.target(), &procedure(P));
}

#[test]
fn open_on_an_unlinked_step_does_nothing() {
    let mut app = at_e1();
    press(&mut app, &[OPEN]);
    assert_eq!(app.target(), &procedure(E1));
    assert_eq!(app.path().len(), 3);
}

#[test]
fn back_restores_the_previous_cursor_and_scroll() {
    let mut app = app();
    press(
        &mut app,
        &[OPEN, DOWN, DOWN, Input::ScrollDown, OPEN, Input::Back],
    );
    assert_eq!(app.target(), &area_target("a"));
    assert_eq!(app.cursor(), 2);
    assert_eq!(app.scroll(), 1);
}

#[test]
fn back_at_the_system_does_nothing() {
    let mut app = app();
    press(&mut app, &[DOWN, Input::Back]);
    assert_eq!(targets(&app), [Target::System]);
    assert_eq!(app.cursor(), 1);
}

#[test]
fn title_lists_the_path_of_page_names() {
    let mut app = at_e1();
    assert_eq!(app.title(), ["Shop", "Alpha", "E1 flow"]);
    press(&mut app, &[DOWN, OPEN]);
    assert_eq!(app.title(), ["Shop", "Alpha", "E1 flow", "Shared part"]);
}

#[test]
fn finder_plain_query_ranks_name_before_summary_and_teleports() {
    let mut app = app();
    press(&mut app, &[Input::StartSearch]);
    let Mode::Finder(finder) = app.mode() else {
        panic!("expected finder");
    };
    assert_eq!(finder.mode, FinderMode::Insert);
    assert!(finder.query.is_empty());

    type_text(&mut app, "part");
    let Mode::Finder(finder) = app.mode() else {
        panic!("expected finder");
    };
    assert_eq!(finder.results[0].target, procedure(P));
    assert_eq!(finder.results[0].from, "E1 flow");

    press(&mut app, &[Input::Confirm]);
    assert_eq!(app.mode(), &Mode::Browse);
    assert_eq!(
        targets(&app),
        [
            Target::System,
            area_target("a"),
            procedure(E1),
            procedure(P)
        ]
    );
}

#[test]
fn finder_here_tree_lists_links_in_reading_order_expands_collapses_and_filters() {
    let mut snapshot = fixture(&[]);
    snapshot.map.areas[0].procedures.push(
        area(
            "a",
            "# Alpha\n\nBody.\n\n## Search the grid\n\nSearches the [grid](data/grid) for a path.\n",
        )
        .procedures
        .remove(0),
    );
    snapshot.map.areas[0].procedures[0] = area(
        "a",
        "# Alpha\n\nBody.\n\n## E1 flow\n\nWhen `e1()` runs.\n\n1. Uses [grid](data/grid) first.\n2. [Plan a path](a/plan-a-path).\n3. [Shared part](a/shared-part).\n",
    )
    .procedures
    .remove(0);
    snapshot.map.areas[0].procedures[3] = area(
        "a",
        "# Alpha\n\nBody.\n\n## Plan a path\n\nPlans a route.\n\n1. [Search the grid](a/search-the-grid).\n2. Loop back to [E1 flow](a/e1-flow).\n",
    )
    .procedures
    .remove(0);
    snapshot.map.data = vec![rosetta::map::Procedure {
        id: "data/grid".into(),
        name: "grid".into(),
        kind: rosetta::map::Kind::Data,
        summary: "A grid.".into(),
        steps: Vec::new(),
        file: ".rosetta/data/d.md".into(),
        line: 1,
    }];

    let mut app = App::new(snapshot);
    press(&mut app, &[OPEN, DOWN, OPEN]);
    assert_eq!(app.target(), &procedure(E1));

    press(&mut app, &[Input::StartSearch]);
    type_text(&mut app, ".");
    let Mode::Finder(finder) = app.mode() else {
        panic!("expected finder");
    };
    let names: Vec<&str> = finder.results.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["grid", "Plan a path", "Shared part"]);
    assert!(!finder.results[0].expandable);
    assert!(finder.results[1].expandable);
    assert!(!finder.results[1].expanded);

    // Esc -> normal mode, j -> Plan a path, l expands Plan a path (cycle back to E1 is skipped)
    press(&mut app, &[Input::Cancel, Input::Down, Input::NextLink]);
    let Mode::Finder(finder) = app.mode() else {
        panic!("expected finder");
    };
    assert_eq!(finder.mode, FinderMode::Normal);
    let names: Vec<&str> = finder.results.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        names,
        ["grid", "Plan a path", "Search the grid", "Shared part"]
    );
    assert_eq!(finder.results[2].depth, 1);

    // h collapses Plan a path
    press(&mut app, &[Input::PrevLink]);
    let Mode::Finder(finder) = app.mode() else {
        panic!("expected finder");
    };
    let names: Vec<&str> = finder.results.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["grid", "Plan a path", "Shared part"]);

    // i returns to insert mode, type " grid" to filter
    press(&mut app, &[Input::StartSearch]);
    type_text(&mut app, " grid");
    let Mode::Finder(finder) = app.mode() else {
        panic!("expected finder");
    };
    let names: Vec<&str> = finder.results.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["grid", "Plan a path", "Search the grid", "grid"]);
}

#[test]
fn finder_empty_query_walks_tree_from_system_and_teleports_by_canonical_path() {
    let mut app = app();
    // Open finder from a deeper page to confirm empty query starts from System.
    press(&mut app, &[OPEN, DOWN, OPEN, Input::StartSearch]);
    let Mode::Finder(finder) = app.mode() else {
        panic!("expected finder");
    };
    assert!(finder.query.is_empty());
    let names: Vec<&str> = finder.results.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Alpha", "Zed"]);
    assert!(finder.results.iter().all(|r| !r.expanded));

    // Esc -> normal, l expands Alpha -> sub-areas then entry points
    press(&mut app, &[Input::Cancel, Input::NextLink]);
    let Mode::Finder(finder) = app.mode() else {
        panic!("expected finder");
    };
    let names: Vec<&str> = finder.results.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Alpha", "Sub", "E1 flow", "E2 flow", "Zed"]);
    assert_eq!(finder.selection, 0);

    // l on expanded Alpha moves to its first child (Sub)
    press(&mut app, &[Input::NextLink]);
    let Mode::Finder(finder) = app.mode() else {
        panic!("expected finder");
    };
    assert_eq!(finder.selection, 1);

    // j moves to E1 flow, l expands E1 flow
    press(&mut app, &[Input::Down, Input::NextLink]);
    let Mode::Finder(finder) = app.mode() else {
        panic!("expected finder");
    };
    let names: Vec<&str> = finder.results.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Alpha",
            "Sub",
            "E1 flow",
            "Shared part",
            "Quota check",
            "E2 flow",
            "Zed"
        ]
    );
    assert_eq!(finder.selection, 2);

    // l moves to first child (Shared part), h on collapsed child moves back to parent (E1 flow)
    press(&mut app, &[Input::NextLink]);
    let Mode::Finder(finder) = app.mode() else {
        panic!("expected finder");
    };
    assert_eq!(finder.selection, 3);
    press(&mut app, &[Input::PrevLink]);
    let Mode::Finder(finder) = app.mode() else {
        panic!("expected finder");
    };
    assert_eq!(finder.selection, 2);

    // Move to Quota check and teleport with L (Open)
    press(&mut app, &[Input::Down, Input::Down, Input::Open]);
    assert_eq!(app.mode(), &Mode::Browse);
    assert_eq!(app.title(), ["Shop", "Alpha", "E1 flow", "Quota check"]);
}

#[test]
fn finder_normal_mode_navigates_teleports_and_cancels_cleanly() {
    let mut app = at_e1();
    press(&mut app, &[DOWN]);
    let origin_cursor = app.cursor();

    // e in insert mode goes into query
    press(&mut app, &[Input::StartSearch, Input::Char('e')]);
    let Mode::Finder(finder) = app.mode() else {
        panic!("expected finder");
    };
    assert_eq!(finder.query, "e");
    assert_eq!(app.target(), &procedure(E1));

    // Esc -> normal, Esc -> close without changing page or cursor
    press(&mut app, &[Input::Cancel, Input::Cancel]);
    assert_eq!(app.mode(), &Mode::Browse);
    assert_eq!(app.target(), &procedure(E1));
    assert_eq!(app.cursor(), origin_cursor);

    // /, Esc -> normal, j -> second result, e -> teleport
    press(&mut app, &[Input::StartSearch, Input::Cancel, Input::Down]);
    let expected = match app.mode() {
        Mode::Finder(finder) => finder.results[1].target.clone(),
        _ => panic!("expected finder"),
    };
    press(&mut app, &[Input::Open]);
    assert_eq!(app.mode(), &Mode::Browse);
    assert_eq!(app.target(), &expected);
}

#[test]
fn finder_name_matches_rank_before_summary_matches() {
    let mut snapshot = fixture(&[]);
    snapshot.map.areas[0].procedures.push(
        area(
            "a",
            "# Alpha\n\nBody.\n\n## Alpha summary\n\nMentions target here.\n",
        )
        .procedures
        .remove(0),
    );
    snapshot.map.areas[0].procedures.push(
        area("a", "# Alpha\n\nBody.\n\n## Target name\n\nOther prose.\n")
            .procedures
            .remove(0),
    );
    let mut app = App::new(snapshot);
    press(&mut app, &[Input::StartSearch]);
    type_text(&mut app, "target");
    let Mode::Finder(finder) = app.mode() else {
        panic!("expected finder");
    };
    let names: Vec<&str> = finder.results.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Target name", "Alpha summary"]);
}

#[test]
fn finder_teleport_of_unreachable_procedure_falls_back_to_its_area() {
    let mut snapshot = fixture(&[]);
    snapshot.map.areas[0]
        .procedures
        .retain(|p| p.id != E2 && p.id != P);
    snapshot.map.areas[0].procedures.retain(|p| p.id != Q);
    snapshot.map.areas[0].procedures.push(
        area(
            "a",
            "# Alpha\n\nBody.\n\n## Loose\n\nUnlinked.\n\n1. Do it.\n",
        )
        .procedures
        .remove(0),
    );
    let mut app = App::new(snapshot);
    search(&mut app, "loose");
    assert_eq!(
        targets(&app),
        [Target::System, area_target("a"), procedure("a/loose")]
    );
}

#[test]
fn stale_anchor_on_q_rolls_up_through_links_and_the_cycle() {
    let snapshot = fixture(&[(Q, Status::Stale)]);
    let rollup = rollup(&snapshot);
    let view = View::new(&snapshot, &rollup);
    for stale in [
        procedure(Q),
        procedure(E1),
        procedure(P),
        procedure(E2),
        area_target("a"),
        Target::System,
    ] {
        assert_eq!(view.status(&stale), Status::Stale, "{stale:?}");
    }
    for fresh in [
        area_target("a/sub"),
        area_target("zed"),
        procedure("zed/lone"),
    ] {
        assert_eq!(view.status(&fresh), Status::Fresh, "{fresh:?}");
    }
}

#[test]
fn broken_anchor_inside_a_cycle_reaches_every_member() {
    let snapshot = fixture(&[(P, Status::Broken)]);
    let rollup = rollup(&snapshot);
    let view = View::new(&snapshot, &rollup);
    assert_eq!(view.status(&procedure(E1)), Status::Broken);
    assert_eq!(view.status(&procedure(P)), Status::Broken);
    assert_eq!(view.status(&Target::System), Status::Broken);
}

#[test]
fn unanchored_procedure_is_pending_and_an_empty_area_is_fresh() {
    let mut snapshot = fixture(&[]);
    snapshot
        .report
        .procedures
        .retain(|check| check.id != "zed/lone");
    snapshot
        .map
        .areas
        .push(area("empty", "# Empty\n\nNothing.\n"));
    let rollup = rollup(&snapshot);
    let view = View::new(&snapshot, &rollup);
    assert_eq!(view.status(&procedure("zed/lone")), Status::Pending);
    assert_eq!(view.status(&area_target("zed")), Status::Pending);
    assert_eq!(view.status(&area_target("empty")), Status::Fresh);
    assert_eq!(view.status(&Target::System), Status::Pending);
}

#[test]
fn drift_filter_hides_pending_only_lines() {
    let mut snapshot = fixture(&[(Q, Status::Fresh)]);
    snapshot.report.procedures.retain(|check| check.id != Q);
    let mut app = App::new(snapshot);
    press(&mut app, &[Input::ToggleDrift]);
    assert_eq!(app.items().len(), 0);
    press(
        &mut app,
        &[Input::ToggleDrift, OPEN, DOWN, OPEN, Input::ToggleDrift],
    );
    assert_eq!(app.target(), &procedure(E1));
    assert!(app.items().is_empty());
}

#[test]
fn drift_filter_hides_fresh_children_and_clamps_the_cursor() {
    let mut app = app_with(&[(Q, Status::Stale)]);
    press(&mut app, &[DOWN]);
    assert_eq!(app.cursor(), 1);
    press(&mut app, &[Input::ToggleDrift]);
    assert!(app.drift_only());
    assert_eq!(app.items().len(), 1);
    assert_eq!(app.cursor(), 0);
    press(&mut app, &[Input::ToggleDrift]);
    assert_eq!(app.items().len(), 2);
}

#[test]
fn drift_filter_hides_unlinked_steps() {
    let mut app = app_with(&[(Q, Status::Stale)]);
    press(&mut app, &[OPEN, DOWN, OPEN, Input::ToggleDrift]);
    assert_eq!(app.target(), &procedure(E1));
    let numbers: Vec<String> = app
        .items()
        .iter()
        .map(|item| match &item.kind {
            ItemKind::Step { number, .. } => number.clone(),
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(numbers, ["2", "3.1"]);
}

#[test]
fn drift_filter_hides_linked_steps_whose_target_is_fresh() {
    let mut app = app_with(&[(E2, Status::Stale)]);
    press(&mut app, &[OPEN, DOWN, OPEN]);
    assert_eq!(app.target(), &procedure(E1));
    press(&mut app, &[Input::ToggleDrift]);
    assert!(app.items().is_empty());
}

#[test]
fn reload_keeps_the_path_and_the_modes() {
    let mut app = at_e1();
    press(&mut app, &[DOWN, OPEN, Input::ToggleDrift]);
    let before = targets(&app);
    let mut changed = fixture(&[(Q, Status::Stale)]);
    changed.problem_count = 4;
    app.reload(changed, Instant::now());
    assert_eq!(targets(&app), before);
    assert!(app.drift_only());
    assert_eq!(app.problem_count(), 4);
    assert_eq!(app.status(), Status::Stale);
}

#[test]
fn reload_lands_on_the_deepest_surviving_screen_and_clamps_the_cursor() {
    let mut app = at_e1();
    press(&mut app, &[DOWN, DOWN, DOWN, OPEN]);
    assert_eq!(app.target(), &procedure(Q));
    let mut alpha = area(
        "a",
        "# Alpha\n\nBody.\n\n## E1 flow\n\nWhen `e1()` runs, runs it.\n\n1. Start it.\n",
    );
    alpha.areas.push(area("a/sub", SUB));
    app.reload(
        snapshot_of(
            vec![alpha, area("zed", ZED)],
            vec![check(E1, Status::Fresh)],
        ),
        Instant::now(),
    );
    assert_eq!(
        targets(&app),
        [Target::System, area_target("a"), procedure(E1)]
    );
    assert_eq!(app.cursor(), 0);
}

#[test]
fn reload_keeps_path_when_step_link_is_gone() {
    let mut app = at_e1();
    press(&mut app, &[DOWN, OPEN]);
    let mut changed = fixture(&[]);
    changed.map.areas[0].procedures[0].steps[1].links.clear();
    app.reload(changed, Instant::now());
    assert_eq!(app.path().len(), 4);
}

#[test]
fn reload_of_an_empty_map_returns_to_the_system() {
    let mut app = at_e1();
    app.reload(snapshot_of(Vec::new(), Vec::new()), Instant::now());
    assert_eq!(targets(&app), [Target::System]);
}

#[test]
fn quit_works_in_every_mode() {
    for prefix in [&[][..], &[Input::StartSearch], &[Input::ToggleHelp]] {
        let mut app = app();
        press(&mut app, prefix);
        assert_eq!(app.handle(Input::Quit), Action::Quit);
    }
}

#[test]
fn help_toggles_and_blocks_navigation() {
    let mut app = app();
    press(&mut app, &[Input::ToggleHelp]);
    assert!(matches!(app.mode(), Mode::Help(_)));
    press(&mut app, &[OPEN]);
    assert_eq!(targets(&app), [Target::System]);
    assert_eq!(app.cursor(), 0);
    assert_eq!(app.mode(), &Mode::Browse);
}

#[test]
fn help_tap_closes_by_itself() {
    let t = Instant::now();
    let mut app = app();
    app.press_help(t);
    assert!(matches!(app.mode(), Mode::Help(_)));
    app.tick(t + Duration::from_millis(650));
    assert!(matches!(app.mode(), Mode::Help(_)));
    app.tick(t + Duration::from_millis(750));
    assert_eq!(app.mode(), &Mode::Browse);
}

#[test]
fn help_hold_stays_open_across_repeats_and_closes_after_release() {
    let t = Instant::now();
    let mut app = app();
    app.press_help(t);
    app.press_help(t + Duration::from_millis(500));
    app.press_help(t + Duration::from_millis(533));
    app.press_help(t + Duration::from_millis(566));
    assert!(matches!(app.mode(), Mode::Help(_)));
    app.tick(t + Duration::from_millis(600));
    assert!(matches!(app.mode(), Mode::Help(_)));
    app.tick(t + Duration::from_millis(700));
    assert_eq!(app.mode(), &Mode::Browse);
}

#[test]
fn help_hold_with_slow_first_repeat_stays_open_past_hold_window() {
    let t = Instant::now();
    let mut app = app();
    app.press_help(t);
    app.press_help(t + Duration::from_millis(660));
    app.tick(t + Duration::from_millis(700));
    assert!(matches!(app.mode(), Mode::Help(_)));
}

#[test]
fn help_closes_on_j_without_moving_cursor_and_quits_on_q() {
    let t = Instant::now();
    let mut app = app();
    app.press_help(t);
    assert_eq!(app.handle(DOWN), Action::Continue);
    assert_eq!(app.mode(), &Mode::Browse);
    assert_eq!(app.cursor(), 0);

    app.press_help(t);
    assert_eq!(app.handle(Input::Quit), Action::Quit);
}

#[test]
fn reload_keeps_help_open_with_same_state() {
    let t = Instant::now();
    let mut app = app();
    app.press_help(t);
    let tapped = app.mode().clone();
    app.reload(fixture(&[]), t);
    assert_eq!(app.mode(), &tapped);

    app.press_help(t + Duration::from_millis(500));
    app.press_help(t + Duration::from_millis(533));
    let held = app.mode().clone();
    assert!(matches!(
        held,
        Mode::Help(HelpState {
            interval: Some(_),
            ..
        })
    ));
    app.reload(fixture(&[]), t);
    assert_eq!(app.mode(), &held);
}

#[test]
fn load_reads_a_directory() {
    let dir = TempDir::new().unwrap();
    write(
        dir.path(),
        ".rosetta/system.md",
        "# Shop\n\nSells. Open Ops.\n",
    );
    write(
        dir.path(),
        ".rosetta/areas/ops.md",
        "# Ops\n\nHolds the Fresh op.\n\n## Fresh op\n\nWhen `run()` is called, summary.\n\n1. Do it.\n",
    );
    write(dir.path(), "src/lib.rs", "a\n");
    fs::create_dir_all(dir.path().join("loose")).unwrap();
    let snapshot = load(dir.path()).unwrap();
    assert_eq!(snapshot.map.areas.len(), 1);
    assert_eq!(snapshot.report.unanchored, ["ops/fresh-op"]);
    assert!(snapshot.report.procedures.is_empty());
    assert!(snapshot.map.problems.is_empty());
    assert_eq!(snapshot.problem_count, 1);
    assert!(snapshot.unmapped.iter().any(|entry| entry.contains("src")));
    let app = App::new(snapshot);
    assert_eq!(app.status(), Status::Pending);
}

#[test]
fn data_page_opens_from_a_step_that_links_it() {
    let mut snap = snapshot_of(
        vec![area(
            "a",
            "# Alpha\n\nHolds E.\n\n## E\n\nWhen started, run.\n\n1. Read [item](data/item).\n",
        )],
        vec![
            check("a/e", Status::Fresh),
            check("data/item", Status::Fresh),
        ],
    );
    let (data, _) = rosetta::map::read::read_data(
        ".rosetta/data/items.md",
        "# Items\n\n## Item\n\nOne item.\n\n- [Sub](data/sub)\n\n## Sub\n\nA sub-item.\n",
    );
    snap.map.data = data;
    let mut app = App::new(snap);
    press(&mut app, &[OPEN, OPEN, OPEN]);
    assert_eq!(
        targets(&app),
        [
            Target::System,
            area_target("a"),
            procedure("a/e"),
            procedure("data/item"),
        ]
    );
    assert_eq!(app.view().kind_label(&procedure("data/item")), Some("data"));
}

#[test]
fn entry_point_lines_and_links() {
    let mut snap = snapshot_of(
        vec![area(
            "a",
            "# Alpha\n\nHolds E.\n\n## E\n\nWhen started, run [op](a/op).\n\n1. Read [item](data/item) and [op](a/op).\n2. Done.\n\n## Op\n\nDoes work.\n",
        )],
        vec![
            check("a/e", Status::Fresh),
            check("a/op", Status::Fresh),
            check("data/item", Status::Fresh),
        ],
    );
    let (data, _) =
        rosetta::map::read::read_data(".rosetta/data/items.md", "# Items\n\n## Item\n\nOne.\n");
    snap.map.data = data;
    let rollup = rollup(&snap);
    let view = View::new(&snap, &rollup);
    let items = view.items(&procedure("a/e"), false);
    assert_eq!(items.len(), 3);
    assert!(matches!(items[0].kind, ItemKind::Summary { .. }));
    assert_eq!(items[0].links.len(), 1);
    assert_eq!(items[0].links[0].target, procedure("a/op"));
    assert_eq!(items[0].links[0].kind, Some(rosetta::map::Kind::Operation));
    assert!(matches!(items[1].kind, ItemKind::Step { .. }));
    assert_eq!(items[1].links.len(), 2);
    assert_eq!(items[1].links[0].target, procedure("data/item"));
    assert_eq!(items[1].links[0].kind, Some(rosetta::map::Kind::Data));
    assert_eq!(items[1].links[1].target, procedure("a/op"));
    assert_eq!(items[1].links[1].kind, Some(rosetta::map::Kind::Operation));
    assert!(items[2].links.is_empty());
}

#[test]
fn data_page_has_parts_part_of_and_appears_in() {
    let mut snap = snapshot_of(
        vec![area(
            "a",
            "# Alpha\n\nHolds E.\n\n## E\n\nWhen started, use [item](data/item).\n\n1. Done.\n",
        )],
        vec![
            check("a/e", Status::Fresh),
            check("data/item", Status::Fresh),
            check("data/sub", Status::Fresh),
            check("data/box", Status::Fresh),
        ],
    );
    let (data, _) = rosetta::map::read::read_data(
        ".rosetta/data/items.md",
        "# Items\n\n## Box\n\nA box.\n\n- [Item](data/item)\n\n## Item\n\nOne item.\n\n- [Sub](data/sub)\n\n## Sub\n\nA sub.\n",
    );
    snap.map.data = data;
    let rollup = rollup(&snap);
    let view = View::new(&snap, &rollup);
    let items = view.items(&procedure("data/item"), false);
    assert_eq!(items.len(), 3);
    assert!(matches!(
        items[0].kind,
        ItemKind::Nav {
            kind: rosetta::tui::view::NavKind::Parts
        }
    ));
    assert_eq!(items[0].links[0].target, procedure("data/sub"));
    assert!(matches!(
        items[1].kind,
        ItemKind::Nav {
            kind: rosetta::tui::view::NavKind::PartOf
        }
    ));
    assert_eq!(items[1].links[0].target, procedure("data/box"));
    assert!(matches!(
        items[2].kind,
        ItemKind::Nav {
            kind: rosetta::tui::view::NavKind::AppearsIn
        }
    ));
    assert_eq!(items[2].links[0].target, procedure("a/e"));
}

#[test]
fn link_cursor_moves_with_h_and_l_and_opens_with_e_and_restores_on_back() {
    let mut snap = snapshot_of(
        vec![area(
            "a",
            "# Alpha\n\nHolds E.\n\n## E\n\nWhen started, run.\n\n1. Use [one](a/op1), [two](a/op2), and [three](a/op3).\n2. Done.\n\n## Op1\n\nFirst.\n\n## Op2\n\nSecond.\n\n## Op3\n\nThird.\n",
        )],
        vec![
            check("a/e", Status::Fresh),
            check("a/op1", Status::Fresh),
            check("a/op2", Status::Fresh),
            check("a/op3", Status::Fresh),
        ],
    );
    snap.map.data = Vec::new();
    let mut app = App::new(snap);
    press(&mut app, &[OPEN, OPEN]); // Area -> E
    assert_eq!(app.cursor(), 0);
    assert_eq!(app.link(), 0);

    // `h` at first link stays at 0.
    press(&mut app, &[Input::PrevLink]);
    assert_eq!(app.link(), 0);

    // `l` twice then `e` opens the third target.
    press(&mut app, &[Input::NextLink, Input::NextLink]);
    assert_eq!(app.link(), 2);
    press(&mut app, &[OPEN]);
    assert_eq!(app.target(), &procedure("a/op3"));

    // `-` returns with cursor on the same line and link.
    press(&mut app, &[Input::Back]);
    assert_eq!(app.target(), &procedure("a/e"));
    assert_eq!(app.cursor(), 0);
    assert_eq!(app.link(), 2);

    // `j` then `k` resets link to 0.
    press(&mut app, &[DOWN, Input::Up]);
    assert_eq!(app.cursor(), 0);
    assert_eq!(app.link(), 0);
}

#[test]
fn operation_without_steps_has_summary_and_appears_in() {
    let mut snap = snapshot_of(
        vec![area(
            "a",
            "# Alpha\n\nHolds E.\n\n## E\n\nWhen started, run [op](a/op).\n\n1. Done.\n\n## Op\n\nReads [item](data/item).\n",
        )],
        vec![
            check("a/e", Status::Fresh),
            check("a/op", Status::Fresh),
            check("data/item", Status::Fresh),
        ],
    );
    let (data, _) =
        rosetta::map::read::read_data(".rosetta/data/items.md", "# Items\n\n## Item\n\nOne.\n");
    snap.map.data = data;
    let rollup = rollup(&snap);
    let view = View::new(&snap, &rollup);
    let items = view.items(&procedure("a/op"), false);
    assert_eq!(items.len(), 2);
    assert!(matches!(items[0].kind, ItemKind::Summary { .. }));
    assert_eq!(items[0].links[0].target, procedure("data/item"));
    assert!(matches!(
        items[1].kind,
        ItemKind::Nav {
            kind: rosetta::tui::view::NavKind::AppearsIn
        }
    ));
    assert_eq!(items[1].links[0].target, procedure("a/e"));
}

#[test]
fn copy_prompt_in_browse_sets_message_and_expires_after_message_time() {
    let mut app = app();
    let now = Instant::now();
    assert_eq!(
        app.handle(Input::CopyPrompt),
        Action::CopyPrompt(UPDATE_PROMPT)
    );
    assert_eq!(
        app.message(),
        Some("prompt copied · paste it to your agent")
    );
    assert_eq!(app.handle(Input::Down), Action::Continue);
    assert_eq!(
        app.message(),
        Some("prompt copied · paste it to your agent")
    );
    app.tick(now + Duration::from_millis(2900));
    assert_eq!(
        app.message(),
        Some("prompt copied · paste it to your agent")
    );
    app.tick(now + Duration::from_millis(3100));
    assert_eq!(app.message(), None);
}

#[test]
fn u_in_finder_insert_mode_types_u() {
    let mut app = app();
    assert_eq!(app.handle(Input::StartSearch), Action::Continue);
    assert_eq!(app.handle(Input::Char('u')), Action::Continue);
    assert!(matches!(app.mode(), Mode::Finder(f) if f.query == "u"));
}

#[test]
fn copy_prompt_copies_map_prompt_while_waiting() {
    let dir = TempDir::new().unwrap();
    rosetta::setup::init(dir.path()).unwrap();
    let mut app = App::new(load(dir.path()).unwrap());
    assert_eq!(
        app.handle(Input::CopyPrompt),
        Action::CopyPrompt(MAP_PROMPT)
    );
    assert_eq!(
        app.message(),
        Some("prompt copied · paste it to your agent")
    );

    app.copied(MAP_PROMPT, Paste::Agent, false);
    assert_eq!(
        app.mode(),
        &Mode::Prompt(Prompt {
            paste: Paste::Agent,
            text: MAP_PROMPT.to_string(),
        })
    );
    assert_eq!(app.handle(Input::Cancel), Action::Continue);
    assert_eq!(app.mode(), &Mode::Browse);
}

#[test]
fn copy_waiting_prompt_copies_when_waiting_and_skips_when_mapped() {
    let dir = TempDir::new().unwrap();
    rosetta::setup::init(dir.path()).unwrap();
    let mut waiting = App::new(load(dir.path()).unwrap());
    assert_eq!(
        waiting.copy_waiting_prompt(),
        Action::CopyPrompt(MAP_PROMPT)
    );
    assert_eq!(
        waiting.message(),
        Some("prompt copied · paste it to your agent")
    );

    let mut mapped = app();
    assert_eq!(mapped.copy_waiting_prompt(), Action::Continue);
    assert_eq!(mapped.message(), None);
}

#[test]
fn reload_equal_snapshot_never_activates() {
    let t0 = Instant::now();
    let mut app = app();
    assert!(!app.agent_active(t0));
    app.reload(fixture(&[]), t0);
    assert!(!app.agent_active(t0));
}

#[test]
fn reload_different_snapshot_activates_until_active_time() {
    let t0 = Instant::now();
    let mut app = app();
    let mut changed = fixture(&[(Q, Status::Stale)]);
    changed.map.system.as_mut().unwrap().name = "Updated".to_string();
    app.reload(changed, t0);
    assert!(app.agent_active(t0));
    assert!(app.agent_active(t0 + Duration::from_secs(9)));
    assert!(!app.agent_active(t0 + Duration::from_secs(11)));
}

#[test]
fn snapshot_passes_agrees_with_agent_verify() {
    let dir = TempDir::new().unwrap();
    write(
        dir.path(),
        ".rosetta/system.md",
        "# Shop\n\nSells things. Open Ops first.\n",
    );
    write(
        dir.path(),
        ".rosetta/areas/ops.md",
        "# Ops\n\nOps holds Start.\n\n## Start\n\nWhen started, runs it.\n\n1. Go.\n",
    );
    write(dir.path(), "src/fresh.rs", "a\nb\nc\n");
    let sha = rosetta::anchor::hash_span(
        dir.path(),
        "src/fresh.rs",
        rosetta::anchor::LineSpan::new(1, 2).unwrap(),
    )
    .unwrap();
    write(
        dir.path(),
        ".rosetta/anchors.json",
        &format!(
            r#"{{"version":5,"procedures":{{"ops/start":{{"sources":[{{"path":"src/fresh.rs","start_line":1,"end_line":2,"sha256":"{sha}"}}]}}}}}}"#
        ),
    );

    let passing_snap = load(dir.path()).unwrap();
    let passing_checked = rosetta::agent::check(dir.path()).unwrap();
    let verdict = rosetta::agent::verify(&passing_checked);
    assert_eq!(passing_snap.passes(), verdict.passed);
    assert!(passing_snap.passes(), "{}", verdict.report);

    // Failing fixture: stale source.
    write(dir.path(), "src/fresh.rs", "changed\nb\nc\n");
    let failing_snap = load(dir.path()).unwrap();
    let failing_checked = rosetta::agent::check(dir.path()).unwrap();
    assert_eq!(
        failing_snap.passes(),
        rosetta::agent::verify(&failing_checked).passed
    );
    assert!(!failing_snap.passes());
}

#[test]
fn reload_failing_to_passing_sets_map_is_ready_message_and_expires() {
    let t0 = Instant::now();
    let mut app = App::new(fixture(&[(Q, Status::Stale)]));
    assert_eq!(app.message(), None);

    let mut passing = fixture(&[]);
    passing.map.system.as_mut().unwrap().name = "Updated".to_string();
    app.reload(passing, t0);
    assert_eq!(app.message(), Some("the map is ready"));

    app.tick(t0 + Duration::from_secs(2));
    assert_eq!(app.message(), Some("the map is ready"));
    app.tick(t0 + Duration::from_secs(4));
    assert_eq!(app.message(), None);
}

#[test]
fn reload_passing_to_passing_does_not_set_map_is_ready_message() {
    let t0 = Instant::now();
    let mut app = app();
    app.reload(fixture(&[(Q, Status::Fresh)]), t0);
    assert_eq!(app.message(), None);

    let mut changed = fixture(&[]);
    changed.coverage.covered = 10;
    app.reload(changed, t0 + Duration::from_secs(1));
    assert_eq!(app.message(), None);
}

#[test]
fn reload_failing_to_passing_stops_agent_active_immediately() {
    let t0 = Instant::now();
    let mut app = App::new(fixture(&[(Q, Status::Stale)]));
    app.reload(fixture(&[]), t0);
    assert!(!app.agent_active(t0));
    assert_eq!(app.spinner_frame(t0), None);
}

#[test]
fn snapshot_issues_counts_stale_and_problem() {
    let passing = fixture(&[]);
    assert_eq!(passing.issues(), 0);
    assert!(passing.passes());

    let mut failing = fixture(&[(Q, Status::Stale)]);
    failing.problem_count = 1;
    assert_eq!(failing.issues(), 2);
    assert!(!failing.passes());

    let mut unmapped = fixture(&[]);
    unmapped.unmapped.push("extra/".to_string());
    assert_eq!(unmapped.issues(), 1);
    assert!(!unmapped.passes());
}

#[test]
fn open_picker_returns_action_and_cancel_in_browse_is_noop() {
    let mut app = app();
    assert_eq!(app.handle(Input::OpenPicker), Action::OpenPicker);
    assert_eq!(app.handle(Input::Cancel), Action::Continue);
    assert_eq!(app.target(), &Target::System);
}

#[test]
fn a_key_does_nothing_in_browse() {
    let mut app = app();
    assert_eq!(app.handle(Input::Char('a')), Action::Continue);
    assert_eq!(app.target(), &Target::System);
}

#[test]
fn idle_for_tracks_time_since_last_change_only_while_not_passing_or_studying() {
    let t0 = Instant::now();
    let mut app = App::new(fixture(&[(Q, Status::Stale)]));
    assert_eq!(app.idle_for(t0), None);

    let mut changed = fixture(&[(Q, Status::Broken)]);
    changed.map.system.as_mut().unwrap().name = "Updated".to_string();
    app.reload(changed, t0);
    assert_eq!(app.idle_for(t0 + Duration::from_secs(119)), None);
    assert_eq!(
        app.idle_for(t0 + Duration::from_secs(120)),
        Some(Duration::from_secs(120))
    );
    assert_eq!(
        app.idle_for(t0 + Duration::from_secs(125)),
        Some(Duration::from_secs(125))
    );

    app.reload(fixture(&[]), t0 + Duration::from_secs(126));
    assert_eq!(app.idle_for(t0 + Duration::from_secs(250)), None);
}

#[test]
fn copied_sets_message_or_opens_prompt_depending_on_clipboard_and_paste_target() {
    let mut mapped = app();
    mapped.copied(UPDATE_PROMPT, Paste::Agent, true);
    assert_eq!(mapped.mode(), &Mode::Browse);
    assert_eq!(
        mapped.message(),
        Some("prompt copied · paste it to your agent")
    );

    mapped.copied("git fetch origin pull/1/head:pr-1", Paste::Terminal, true);
    assert_eq!(mapped.mode(), &Mode::Browse);
    assert_eq!(
        mapped.message(),
        Some("command copied · run it in your terminal")
    );

    mapped.copied(UPDATE_PROMPT, Paste::Agent, false);
    assert_eq!(
        mapped.mode(),
        &Mode::Prompt(Prompt {
            paste: Paste::Agent,
            text: UPDATE_PROMPT.to_string(),
        })
    );
    assert_eq!(mapped.message(), None);

    mapped.reload(fixture(&[]), Instant::now());
    assert_eq!(
        mapped.mode(),
        &Mode::Prompt(Prompt {
            paste: Paste::Agent,
            text: UPDATE_PROMPT.to_string(),
        })
    );

    assert_eq!(mapped.handle(Input::Down), Action::Continue);
    assert_eq!(mapped.mode(), &Mode::Browse);
    assert_eq!(mapped.frame().cursor, 0);

    mapped.copied(UPDATE_PROMPT, Paste::Agent, false);
    assert_eq!(mapped.handle(Input::Quit), Action::Quit);

    let dir = TempDir::new().unwrap();
    rosetta::setup::init(dir.path()).unwrap();
    let mut waiting = App::new(load(dir.path()).unwrap());
    assert!(!waiting.map_prompt_copied());
    waiting.copied(MAP_PROMPT, Paste::Agent, false);
    assert!(!waiting.map_prompt_copied());
    assert_eq!(
        waiting.mode(),
        &Mode::Prompt(Prompt {
            paste: Paste::Agent,
            text: MAP_PROMPT.to_string(),
        })
    );
    assert_eq!(waiting.message(), None);

    waiting.copied(UPDATE_PROMPT, Paste::Agent, true);
    assert!(!waiting.map_prompt_copied());

    waiting.copied(MAP_PROMPT, Paste::Agent, true);
    assert!(waiting.map_prompt_copied());

    waiting.copied(MAP_PROMPT, Paste::Agent, false);
    assert!(waiting.map_prompt_copied());
}

#[test]
fn reload_only_marks_writing_when_map_anchors_or_survey_change() {
    let t0 = Instant::now();
    let mut app = App::new(fixture(&[(Q, Status::Stale)]));
    assert!(!app.is_writing(t0));
    assert!(!app.agent_active(t0));

    let mut report_and_coverage = fixture(&[(Q, Status::Broken)]);
    report_and_coverage.coverage.covered = 99;
    app.reload(report_and_coverage.clone(), t0);
    assert!(!app.is_writing(t0));
    assert!(!app.agent_active(t0));

    let mut map_changed = report_and_coverage;
    map_changed.map.system.as_mut().unwrap().name = "Changed".to_string();
    app.reload(map_changed, t0);
    assert!(app.agent_active(t0));
    assert!(app.is_writing(t0));
    assert!(app.is_writing(t0 + Duration::from_secs(120)));
    assert!(!app.is_writing(t0 + Duration::from_secs(121)));
}

#[test]
fn resume_writing_restores_recent_write_only_within_writing_time_and_when_failing() {
    let t0 = Instant::now();
    let mut failing = App::new(fixture(&[(Q, Status::Stale)]));
    failing.resume_writing(Duration::from_secs(30), t0);
    assert!(failing.is_writing(t0));
    assert!(failing.is_writing(t0 + Duration::from_secs(90)));
    assert!(!failing.is_writing(t0 + Duration::from_secs(91)));

    let mut too_old = App::new(fixture(&[(Q, Status::Stale)]));
    too_old.resume_writing(Duration::from_secs(121), t0);
    assert!(!too_old.is_writing(t0));

    let mut passing = App::new(fixture(&[]));
    passing.resume_writing(Duration::from_secs(30), t0);
    assert!(!passing.is_writing(t0));
}

#[test]
fn last_write_finds_newest_of_nested_files() {
    let dir = TempDir::new().unwrap();
    assert_eq!(rosetta::tui::load::last_write(dir.path()), None);

    let nested = dir.path().join(".rosetta/areas/01-core");
    std::fs::create_dir_all(&nested).unwrap();
    let older = dir.path().join(".rosetta/system.md");
    let newer = nested.join("flow.md");
    std::fs::write(&older, "old").unwrap();
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&newer, "new").unwrap();

    let newest = rosetta::tui::load::last_write(dir.path()).unwrap();
    let newer_mtime = std::fs::metadata(&newer).unwrap().modified().unwrap();
    assert_eq!(newest, newer_mtime);
}

#[test]
fn map_state_covers_each_state_and_precedence() {
    let t0 = Instant::now();

    // Matches
    let passing = App::new(fixture(&[]));
    assert_eq!(passing.map_state(), MapState::Matches);

    // Drifted beats Writing
    let mut drifted_and_writing = App::new(fixture(&[(Q, Status::Stale)]));
    drifted_and_writing.resume_writing(Duration::from_secs(10), t0);
    assert_eq!(drifted_and_writing.map_state(), MapState::Drifted);

    // Writing beats Unfinished and Problems
    let mut writing_over_unfinished = fixture(&[]);
    writing_over_unfinished
        .report
        .unanchored
        .push(Q.to_string());
    let mut writing_app = App::new(writing_over_unfinished);
    writing_app.resume_writing(Duration::from_secs(10), t0);
    assert_eq!(writing_app.map_state(), MapState::Writing);

    let mut writing_over_problems = fixture(&[]);
    writing_over_problems.problem_count = 2;
    let mut writing_problems_app = App::new(writing_over_problems);
    writing_problems_app.resume_writing(Duration::from_secs(10), t0);
    assert_eq!(writing_problems_app.map_state(), MapState::Writing);

    // Unfinished via swarm, unanchored, or named area with no page
    let mut unfinished_unanchored = fixture(&[]);
    unfinished_unanchored.report.unanchored.push(Q.to_string());
    assert_eq!(
        App::new(unfinished_unanchored).map_state(),
        MapState::Unfinished
    );

    let mut unfinished_named = fixture(&[]);
    unfinished_named
        .map
        .system
        .as_mut()
        .unwrap()
        .paragraphs
        .push("See [Missing](missing).".to_string());
    unfinished_named.problem_count = 1;
    assert_eq!(App::new(unfinished_named).map_state(), MapState::Unfinished);

    let mut unfinished_swarm = fixture(&[]);
    unfinished_swarm.problem_count = 1;
    unfinished_swarm.map.swarm = Some(Vec::new());
    assert_eq!(App::new(unfinished_swarm).map_state(), MapState::Unfinished);

    // Problems(n) = problem_count + orphans + unmapped
    let mut problems = fixture(&[]);
    problems.problem_count = 2;
    problems.report.orphans.push("old/flow".to_string());
    problems.unmapped.push("extra/".to_string());
    assert_eq!(App::new(problems).map_state(), MapState::Problems(4));
}

#[test]
fn resume_writing_ignores_fresh_init_but_activates_once_area_exists() {
    let dir = TempDir::new().unwrap();
    rosetta::setup::init(dir.path()).unwrap();
    let now = Instant::now();

    let mut fresh = App::new(rosetta::tui::load::load(dir.path()).unwrap());
    fresh.resume_writing(Duration::ZERO, now);
    assert!(!fresh.agent_active(now));
    assert!(!fresh.is_writing(now));

    std::fs::write(
        dir.path().join(".rosetta/areas/ops.md"),
        "# Ops\n\nOps.\n\n## Start\n\nWhen started, runs.\n",
    )
    .unwrap();
    let mut with_area = App::new(rosetta::tui::load::load(dir.path()).unwrap());
    with_area.resume_writing(Duration::ZERO, now);
    assert!(with_area.agent_active(now));
    assert!(with_area.is_writing(now));
}
