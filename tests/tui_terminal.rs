use std::time::Instant;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use rosetta::tui::app::{HelpState, Input, Mode, Paste, Prompt, UPDATE_PROMPT};
use rosetta::tui::finder::{Finder, FinderMode};
use rosetta::tui::style::Theme;
use rosetta::tui::view::Target;
use rosetta::tui::{input_from_key, osc52, prompt_rows, prompt_text};

fn press(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn ch(c: char) -> KeyEvent {
    press(KeyCode::Char(c))
}

fn finder(mode: FinderMode) -> Mode {
    Mode::Finder(Finder {
        origin: Target::System,
        query: String::new(),
        mode,
        results: Vec::new(),
        selection: 0,
        expanded: Default::default(),
    })
}

#[test]
fn browse_keys_map_to_inputs() {
    let table = [
        ('j', Input::Down),
        ('k', Input::Up),
        ('l', Input::NextLink),
        ('h', Input::PrevLink),
        ('L', Input::Open),
        ('H', Input::Back),
        ('J', Input::ScrollDown),
        ('K', Input::ScrollUp),
        ('/', Input::StartSearch),
        ('d', Input::ToggleDrift),
        ('u', Input::CopyPrompt),
        ('?', Input::ToggleHelp),
        ('r', Input::OpenPicker),
        ('q', Input::Quit),
    ];
    for (key, input) in table {
        assert_eq!(input_from_key(ch(key), &Mode::Browse), Some(input), "{key}");
    }
    assert_eq!(
        input_from_key(press(KeyCode::Esc), &Mode::Browse),
        Some(Input::Cancel)
    );
    let ctrl_o = KeyEvent::new(KeyCode::Char('o'), KeyModifiers::CONTROL);
    assert_eq!(input_from_key(ctrl_o, &Mode::Browse), None);
    assert_eq!(input_from_key(ch('e'), &Mode::Browse), None);
    assert_eq!(input_from_key(ch('-'), &Mode::Browse), None);
    assert_eq!(input_from_key(ch('x'), &Mode::Browse), None);
}

#[test]
fn arrows_enter_esc_backspace_page_keys_do_nothing_in_browse() {
    let codes = [
        KeyCode::Down,
        KeyCode::Up,
        KeyCode::Right,
        KeyCode::Enter,
        KeyCode::Left,
        KeyCode::Backspace,
        KeyCode::PageDown,
        KeyCode::PageUp,
    ];
    for code in codes {
        assert_eq!(input_from_key(press(code), &Mode::Browse), None, "{code:?}");
    }
}

#[test]
fn finder_keys_map_to_inputs() {
    let insert = finder(FinderMode::Insert);
    assert_eq!(
        input_from_key(press(KeyCode::Enter), &insert),
        Some(Input::Confirm)
    );
    assert_eq!(
        input_from_key(press(KeyCode::Esc), &insert),
        Some(Input::Cancel)
    );
    assert_eq!(
        input_from_key(press(KeyCode::Backspace), &insert),
        Some(Input::Backspace)
    );
    assert_eq!(input_from_key(ch('a'), &insert), Some(Input::Char('a')));
    assert_eq!(input_from_key(ch('e'), &insert), Some(Input::Char('e')));
    assert_eq!(input_from_key(ch('H'), &insert), Some(Input::Char('H')));
    assert_eq!(input_from_key(ch('L'), &insert), Some(Input::Char('L')));
    assert_eq!(input_from_key(ch('-'), &insert), Some(Input::Char('-')));
    assert_eq!(input_from_key(ch('j'), &insert), Some(Input::Char('j')));
    assert_eq!(input_from_key(ch('u'), &insert), Some(Input::Char('u')));
    assert_eq!(input_from_key(press(KeyCode::Up), &insert), None);
    let alt = KeyEvent::new(KeyCode::Char('a'), KeyModifiers::ALT);
    assert_eq!(input_from_key(alt, &insert), None);

    let normal = finder(FinderMode::Normal);
    assert_eq!(input_from_key(ch('j'), &normal), Some(Input::Down));
    assert_eq!(input_from_key(ch('k'), &normal), Some(Input::Up));
    assert_eq!(input_from_key(ch('l'), &normal), Some(Input::NextLink));
    assert_eq!(input_from_key(ch('h'), &normal), Some(Input::PrevLink));
    assert_eq!(input_from_key(ch('L'), &normal), Some(Input::Open));
    assert_eq!(input_from_key(ch('e'), &normal), None);
    assert_eq!(input_from_key(ch('-'), &normal), None);
    assert_eq!(input_from_key(press(KeyCode::Enter), &normal), None);
    assert_eq!(input_from_key(ch('i'), &normal), Some(Input::StartSearch));
    assert_eq!(input_from_key(ch('/'), &normal), Some(Input::StartSearch));
    assert_eq!(
        input_from_key(press(KeyCode::Esc), &normal),
        Some(Input::Cancel)
    );
}

fn help_mode() -> Mode {
    Mode::Help(HelpState {
        last_press: Instant::now(),
        interval: None,
    })
}

#[test]
fn help_keys_map_to_inputs() {
    let help = help_mode();
    assert_eq!(input_from_key(ch('?'), &help), Some(Input::ToggleHelp));
    assert_eq!(
        input_from_key(press(KeyCode::Esc), &help),
        Some(Input::Cancel)
    );
    assert_eq!(input_from_key(ch('q'), &help), Some(Input::Quit));
    assert_eq!(input_from_key(ch('j'), &help), Some(Input::Cancel));
}

#[test]
fn ctrl_c_quits_in_every_mode() {
    let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    for mode in [
        Mode::Browse,
        finder(FinderMode::Insert),
        finder(FinderMode::Normal),
        help_mode(),
    ] {
        assert_eq!(input_from_key(ctrl_c, &mode), Some(Input::Quit));
    }
}

#[test]
fn release_events_are_ignored() {
    let release = KeyEvent::new_with_kind(
        KeyCode::Char('q'),
        KeyModifiers::NONE,
        KeyEventKind::Release,
    );
    for mode in [
        Mode::Browse,
        finder(FinderMode::Insert),
        finder(FinderMode::Normal),
        help_mode(),
    ] {
        assert_eq!(input_from_key(release, &mode), None);
    }
    let repeat =
        KeyEvent::new_with_kind(KeyCode::Char('j'), KeyModifiers::NONE, KeyEventKind::Repeat);
    assert_eq!(input_from_key(repeat, &Mode::Browse), Some(Input::Down));
}

#[test]
fn shifted_uppercase_scrolls() {
    let shifted = KeyEvent::new(KeyCode::Char('J'), KeyModifiers::SHIFT);
    assert_eq!(
        input_from_key(shifted, &Mode::Browse),
        Some(Input::ScrollDown)
    );
    assert_eq!(
        input_from_key(ch('J'), &Mode::Browse),
        Some(Input::ScrollDown)
    );
    let shifted_k = KeyEvent::new(KeyCode::Char('K'), KeyModifiers::SHIFT);
    assert_eq!(
        input_from_key(shifted_k, &Mode::Browse),
        Some(Input::ScrollUp)
    );
}

fn send_key(app: &mut rosetta::tui::app::App, key: KeyEvent) {
    if let Some(input) = input_from_key(key, app.mode()) {
        app.handle(input);
    }
}

#[test]
fn key_sequences_open_back_and_finder_teleport() {
    use rosetta::anchor::Report;
    use rosetta::map::read::{read_area, read_system};
    use rosetta::map::Map;
    use rosetta::tui::app::App;
    use rosetta::tui::load::Snapshot;

    let area_md = "# Area\n\nHolds Main.\n\n## Main\n\nWhen started, runs.\n\n1. Call [one](a/one), [two](a/two), and [three](a/three).\n\n## One\n\nFirst.\n\n## Two\n\nSecond.\n\n## Three\n\nThird.\n";
    let (system, _) = read_system(".rosetta/system.md", "# Sys\n\nSystem.\n");
    let (area, problems) = read_area(".rosetta/areas/a.md", "a", area_md);
    assert!(problems.is_empty(), "{problems:?}");
    let snapshot = Snapshot {
        map: Map {
            system,
            areas: vec![area.unwrap()],
            data: Vec::new(),
            swarm: None,
            problems: Vec::new(),
        },
        anchors: rosetta::anchor::Anchors::default(),
        report: Report::default(),
        problem_count: 0,
        problems: Vec::new(),
        unmapped: Vec::new(),
        coverage: rosetta::anchor::Coverage::default(),
        survey: None,
    };
    let mut app = App::new(snapshot);

    // Enter Area -> Main.
    send_key(&mut app, ch('L'));
    send_key(&mut app, ch('L'));
    assert_eq!(app.target(), &Target::Procedure("a/main".to_string()));

    // `e` and `-` do nothing on a page.
    let before = app.frame().clone();
    send_key(&mut app, ch('e'));
    send_key(&mut app, ch('-'));
    assert_eq!(app.target(), &Target::Procedure("a/main".to_string()));
    assert_eq!(app.frame().cursor, before.cursor);
    assert_eq!(app.frame().link, before.link);

    // `l` twice then `L` opens the third target.
    send_key(&mut app, ch('l'));
    send_key(&mut app, ch('l'));
    assert_eq!(app.frame().link, 2);
    send_key(&mut app, ch('L'));
    assert_eq!(app.target(), &Target::Procedure("a/three".to_string()));

    // `H` returns with the same line and link.
    send_key(&mut app, ch('H'));
    assert_eq!(app.target(), &Target::Procedure("a/main".to_string()));
    assert_eq!(app.frame().cursor, before.cursor);
    assert_eq!(app.frame().link, 2);

    // Re-enter `a/three`, then test finder: `/` opens insert mode, typed `L` goes into the query.
    send_key(&mut app, ch('L'));
    assert_eq!(app.target(), &Target::Procedure("a/three".to_string()));
    send_key(&mut app, ch('/'));
    send_key(&mut app, ch('L'));
    assert!(matches!(app.mode(), Mode::Finder(f) if f.query == "L"));

    // Clear query, switch to normal mode with `Esc`, `l` expands area, `j`, `L` teleports to `a/main`.
    send_key(&mut app, press(KeyCode::Backspace));
    send_key(&mut app, press(KeyCode::Esc));
    send_key(&mut app, ch('l'));
    send_key(&mut app, ch('j'));
    send_key(&mut app, ch('L'));
    assert!(matches!(app.mode(), Mode::Browse));
    assert_eq!(app.target(), &Target::Procedure("a/main".to_string()));
}

#[test]
fn osc52_encodes_standard_base64_and_update_prompt() {
    assert_eq!(osc52("hello"), "\x1b]52;c;aGVsbG8=\x07");
    assert_eq!(osc52(""), "\x1b]52;c;\x07");
    assert_eq!(osc52("a"), "\x1b]52;c;YQ==\x07");
    assert_eq!(osc52("ab"), "\x1b]52;c;YWI=\x07");
    assert!(osc52(UPDATE_PROMPT).contains(
        "UnVuIHRoZSBjb21tYW5kIGByb3NldHRhIHNwZWNgIGFuZCBmb2xsb3cgaXRzIGluc3RydWN0aW9ucyB0byB1cGRhdGUgdGhlIG1hcC4="
    ));
}

#[test]
fn prompt_text_formats_agent_and_terminal_with_and_without_color() {
    let long = "first line ".repeat(20) + "\nsecond line";
    let agent = Prompt {
        paste: Paste::Agent,
        text: long.clone(),
    };
    let terminal = Prompt {
        paste: Paste::Terminal,
        text: "git fetch origin pull/1/head:pr-1".to_string(),
    };
    let color = Theme { color: true };
    let no_color = Theme { color: false };

    let agent_color = prompt_text(&agent, color);
    assert_eq!(
        agent_color,
        format!(
            "\r\n\x1b[38;5;243mCopy this to your mapping agent:\x1b[0m\r\n\r\n\x1b[1m{}\x1b[0m\r\n\r\n\x1b[38;5;243mPress Esc to go back.\x1b[0m\r\n",
            long.replace('\n', "\r\n")
        )
    );

    let agent_plain = prompt_text(&agent, no_color);
    assert_eq!(
        agent_plain,
        format!(
            "\r\nCopy this to your mapping agent:\r\n\r\n\x1b[1m{}\x1b[0m\r\n\r\nPress Esc to go back.\r\n",
            long.replace('\n', "\r\n")
        )
    );

    let term_color = prompt_text(&terminal, color);
    assert_eq!(
        term_color,
        "\r\n\x1b[38;5;243mRun this in your terminal, then press r and pick the pull request again:\x1b[0m\r\n\r\n\x1b[1mgit fetch origin pull/1/head:pr-1\x1b[0m\r\n\r\n\x1b[38;5;243mPress Esc to go back.\x1b[0m\r\n"
    );

    let term_plain = prompt_text(&terminal, no_color);
    assert_eq!(
        term_plain,
        "\r\nRun this in your terminal, then press r and pick the pull request again:\r\n\r\n\x1b[1mgit fetch origin pull/1/head:pr-1\x1b[0m\r\n\r\nPress Esc to go back.\r\n"
    );

    for out in [&agent_color, &agent_plain, &term_color, &term_plain] {
        assert!(!out.contains("Any key"), "unexpected Any key in {out:?}");
        assert!(
            out.ends_with("Press Esc to go back.\x1b[0m\r\n")
                || out.ends_with("Press Esc to go back.\r\n"),
            "missing footer in {out:?}"
        );
        for ch in ['│', '─', '╭', '╮', '╰', '╯'] {
            assert!(!out.contains(ch), "unexpected box char {ch:?} in {out:?}");
        }
    }
}

#[test]
fn prompt_rows_counts_wrapped_and_multiline_prompts() {
    let prompt = Prompt {
        paste: Paste::Agent,
        text: "1234567890".to_string(),
    };
    // 3 empty lines + heading (32 chars) + body (10 chars) + footer (21 chars).
    assert_eq!(prompt_rows(&prompt, 80), 6);
    // At width 10, body is an exact multiple (10 -> 1 row), heading (32 -> 4), footer (21 -> 3).
    assert_eq!(prompt_rows(&prompt, 10), 3 + 4 + 1 + 3);
    // At width 9, body wraps (10 -> 2 rows), heading (31 -> 4), footer (21 -> 3).
    assert_eq!(prompt_rows(&prompt, 9), 3 + 4 + 2 + 3);
    // At width 0, treated as 1.
    assert_eq!(prompt_rows(&prompt, 0), prompt_rows(&prompt, 1));

    let multiline = Prompt {
        paste: Paste::Agent,
        text: "first\nsecond".to_string(),
    };
    assert_eq!(prompt_rows(&multiline, 80), 7);
}

#[test]
fn prompt_mode_keys_accept_only_esc_q_and_ctrl_c() {
    let mode = Mode::Prompt(Prompt {
        paste: Paste::Agent,
        text: "hello".to_string(),
    });
    assert_eq!(
        input_from_key(press(KeyCode::Esc), &mode),
        Some(Input::Cancel)
    );
    assert_eq!(input_from_key(ch('q'), &mode), Some(Input::Quit));
    assert_eq!(
        input_from_key(
            KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
            &mode
        ),
        Some(Input::Quit)
    );
    for ignored in [ch('j'), press(KeyCode::Enter), ch('u')] {
        assert_eq!(input_from_key(ignored, &mode), None);
    }
}

#[cfg(unix)]
mod clipboard_tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    use rosetta::tui::clipboard::{copy, terminal_copies};
    use tempfile::TempDir;

    fn write_script(dir: &Path, name: &str, body: &str) {
        let path = dir.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        let mut perms = fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&path, perms).unwrap();
    }

    #[test]
    fn copy_pipes_text_to_xclip_on_search_path() {
        let dir = TempDir::new().unwrap();
        let out = dir.path().join("out.txt");
        write_script(dir.path(), "xclip", &format!("cat > '{}'", out.display()));
        assert!(copy("hello clipboard", dir.path().as_os_str()));
        assert_eq!(fs::read_to_string(&out).unwrap(), "hello clipboard");
    }

    #[test]
    fn copy_falls_back_to_xsel_when_xclip_fails() {
        let dir = TempDir::new().unwrap();
        let out = dir.path().join("xsel.txt");
        write_script(dir.path(), "xclip", "exit 1");
        write_script(dir.path(), "xsel", &format!("cat > '{}'", out.display()));
        assert!(copy("fallback text", dir.path().as_os_str()));
        assert_eq!(fs::read_to_string(&out).unwrap(), "fallback text");
    }

    #[test]
    fn copy_returns_false_when_no_program_found() {
        let dir = TempDir::new().unwrap();
        assert!(!copy("nothing", dir.path().as_os_str()));
    }

    fn env_from<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |key| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| (*v).to_string())
        }
    }

    #[test]
    fn terminal_copies_accepts_known_terminals_and_rejects_others() {
        let accepted = [
            ("TERM", "xterm-ghostty"),
            ("TERM", "xterm-kitty"),
            ("TERM", "alacritty"),
            ("TERM", "alacritty-direct"),
            ("TERM", "foot"),
            ("TERM", "foot-extra"),
            ("TERM", "wezterm"),
            ("TERM", "wezterm-256color"),
            ("TERM_PROGRAM", "ghostty"),
            ("TERM_PROGRAM", "WezTerm"),
            ("WT_SESSION", "some-guid"),
        ];
        for (key, value) in accepted {
            assert!(
                terminal_copies(env_from(&[(key, value)])),
                "expected {key}={value} to be accepted"
            );
        }

        assert!(!terminal_copies(env_from(&[("TERM", "xterm-256color")])));
        assert!(!terminal_copies(env_from(&[("TERM", "footsomething")])));
        assert!(!terminal_copies(env_from(&[])));
    }

    #[test]
    fn terminal_copies_rejects_multiplexers_unless_empty() {
        for mux in ["TMUX", "STY", "ZELLIJ"] {
            assert!(
                !terminal_copies(env_from(&[("TERM", "xterm-ghostty"), (mux, "1")])),
                "expected {mux}=1 to reject"
            );
        }
        assert!(terminal_copies(env_from(&[
            ("TERM", "xterm-ghostty"),
            ("TMUX", "")
        ])));
    }
}
