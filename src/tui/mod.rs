pub mod app;
pub mod clipboard;
pub mod finder;
pub mod load;
pub mod review;
pub mod review_draw;
pub mod rose;
pub mod style;
pub mod text;
pub mod ui;
pub mod view;

use std::env;
use std::fmt::{self, Write as _};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use ratatui::crossterm::cursor::{MoveToColumn, MoveUp};
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::text::Line;
use ratatui::DefaultTerminal;

use crate::anchor::read_anchors;
use crate::map::{self, LoadError};
use crate::review::{self as review_lib, Git, ReviewError};

use app::{Action, App, Input, Mode, Paste, PickerEntry, Prompt};
use finder::FinderMode;
use load::load;
use review::Review;
use style::Theme;

const RELOAD_INTERVAL: Duration = Duration::from_secs(1);

struct ReviewSession {
    work: PathBuf,
}

/// Why the TUI could not run.
#[derive(Debug)]
pub enum TuiError {
    Load(LoadError),
    Terminal(io::Error),
}

impl fmt::Display for TuiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TuiError::Load(error) => error.fmt(f),
            TuiError::Terminal(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for TuiError {}

/// Returns the terminal width in columns, or `None` when it cannot be queried.
pub fn terminal_columns() -> Option<u16> {
    ratatui::crossterm::terminal::size()
        .ok()
        .map(|(columns, _)| columns)
}

/// Runs the TUI on `<repo_root>/.rosetta/` until the user quits. Loads the map before
/// touching the terminal, so `Load` errors leave the terminal untouched. The terminal
/// is restored on every path out of the loop.
pub fn run(repo_root: &Path, copy_map_prompt: bool) -> Result<(), TuiError> {
    let snapshot = load(repo_root).map_err(TuiError::Load)?;
    let mut app = App::new(snapshot);
    if let Some(modified) = load::last_write(repo_root) {
        let age = SystemTime::now()
            .duration_since(modified)
            .unwrap_or(Duration::ZERO);
        app.resume_writing(age, Instant::now());
    }
    let git = Git::new(repo_root);
    let theme = Theme::from_env();
    let mut terminal = ratatui::try_init().map_err(TuiError::Terminal)?;
    let result = event_loop(
        &mut terminal,
        &mut app,
        theme,
        repo_root,
        &git,
        copy_map_prompt,
    );
    ratatui::restore();
    result.map_err(TuiError::Terminal)
}

fn event_loop(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    theme: Theme,
    repo_root: &Path,
    git: &Git,
    copy_map_prompt: bool,
) -> io::Result<()> {
    if copy_map_prompt {
        if let Action::CopyPrompt(text) = app.copy_waiting_prompt() {
            let copied = copy_prompt(terminal, text)?;
            app.copied(text, Paste::Agent, copied);
        }
    }
    let mut review_session: Option<ReviewSession> = None;
    let mut prompt_printed_rows: Option<u16> = None;
    let mut deadline = Instant::now() + RELOAD_INTERVAL;
    loop {
        if let Mode::Prompt(prompt) = app.mode() {
            if prompt_printed_rows.is_none() {
                let width = terminal.size()?.width;
                execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
                let backend = terminal.backend_mut();
                backend.write_all(prompt_text(prompt, theme).as_bytes())?;
                backend.flush()?;
                prompt_printed_rows = Some(prompt_rows(prompt, width));
            }
        } else {
            prompt_printed_rows = None;
            terminal.draw(|frame| ui::draw(frame, app, theme))?;
        }
        let now = Instant::now();
        let mut wait = deadline.saturating_duration_since(now);
        if matches!(app.mode(), Mode::Help(_)) {
            wait = wait.min(Duration::from_millis(30));
        }
        if app.agent_active(now) {
            wait = wait.min(Duration::from_millis(100));
        }
        if let Some(remaining) = app.message_remaining(now) {
            wait = wait.min(remaining);
        }
        if event::poll(wait)? {
            if let Event::Key(key) = event::read()? {
                if let Some(input) = input_from_key(key, app.mode()) {
                    if let Mode::Prompt(prompt) = app.mode() {
                        let now_width = terminal.size()?.width;
                        let now_rows = prompt_rows(prompt, now_width);
                        let rows = prompt_printed_rows.take().unwrap_or(now_rows).min(now_rows);
                        if rows > 0 {
                            execute!(terminal.backend_mut(), MoveUp(rows))?;
                        }
                        execute!(
                            terminal.backend_mut(),
                            MoveToColumn(0),
                            Clear(ClearType::FromCursorDown),
                            EnterAlternateScreen
                        )?;
                        // `Terminal::clear` queries cursor position (`ESC[6n`), which times out if the terminal does not reply.
                        let size = terminal.size()?;
                        terminal.resize(size.into())?;
                    }
                    if input == Input::ToggleHelp {
                        app.press_help(Instant::now());
                    } else {
                        match app.handle(input) {
                            Action::Continue => {}
                            Action::CopyPrompt(text) => {
                                let copied = copy_prompt(terminal, text)?;
                                app.copied(text, Paste::Agent, copied);
                            }
                            Action::OpenPicker => match load_picker_entries(git) {
                                Ok((entries, nothing_staged)) => {
                                    app.open_picker(entries, nothing_staged);
                                }
                                Err(error) => {
                                    app.open_picker(Vec::new(), false);
                                    app.picker_message(error.to_string());
                                }
                            },
                            Action::Begin(query) => {
                                begin_review(
                                    terminal,
                                    app,
                                    repo_root,
                                    git,
                                    &query,
                                    &mut review_session,
                                )?;
                            }
                            Action::LeaveReview => {
                                if let Some(session) = review_session.take() {
                                    let _ = review_lib::finish(git, &session.work);
                                }
                                if let Ok(snapshot) = load(repo_root) {
                                    app.leave_review(snapshot);
                                }
                            }
                            Action::Quit => {
                                if let Some(session) = review_session.take() {
                                    let _ = review_lib::finish(git, &session.work);
                                }
                                return Ok(());
                            }
                        }
                    }
                }
            }
        }
        let now = Instant::now();
        app.tick(now);
        if now >= deadline {
            // A failed reload keeps the last good snapshot: an agent may be mid-edit.
            let active_root = review_session
                .as_ref()
                .map_or(repo_root, |session| session.work.as_path());
            if let Ok(snapshot) = load(active_root) {
                app.reload(snapshot, now);
            }
            if let Some(session) = &review_session {
                if let Ok(text) = std::fs::read_to_string(session.work.join("check.md")) {
                    app.set_review_check(review_lib::read_check(&text));
                }
                if let Ok(text) = std::fs::read_to_string(session.work.join("corrections.md")) {
                    app.set_review_written(Some(review_lib::parse_corrections(&text)));
                }
            }
            deadline = Instant::now() + RELOAD_INTERVAL;
        }
    }
}

pub fn load_picker_entries(git: &Git) -> Result<(Vec<PickerEntry>, bool), ReviewError> {
    git.check_ready()?;
    let has_staged = git.has_staged()?;
    let has_uncommitted = git.has_uncommitted()?;
    let mut entries = Vec::new();
    if has_staged {
        entries.push(PickerEntry::staged());
    }
    for candidate in git.candidates()? {
        entries.push(PickerEntry::from_candidate(&candidate));
    }
    Ok((entries, !has_staged && has_uncommitted))
}

fn begin_review(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    repo_root: &Path,
    git: &Git,
    query: &str,
    review_session: &mut Option<ReviewSession>,
) -> io::Result<()> {
    if query.is_empty() {
        return Ok(());
    }
    let target = if query == PickerEntry::STAGED_QUERY {
        Ok(review_lib::Target::Staged)
    } else {
        review_lib::pick(git, query)
    };
    let begun = match target
        .and_then(|target| review_lib::begin(git, repo_root, &target, &env::temp_dir()))
    {
        Ok(begun) => begun,
        Err(ReviewError::PullMissing(n)) => {
            let cmd = review_lib::fetch_command(n);
            let copied = copy_prompt(terminal, &cmd)?;
            app.picker_message(ReviewError::PullMissing(n).to_string());
            app.copied(&cmd, Paste::Terminal, copied);
            return Ok(());
        }
        Err(error) => {
            app.picker_message(error.to_string());
            return Ok(());
        }
    };
    let before = match map::load(&begun.before_root) {
        Ok(map) => map,
        Err(error) => {
            app.picker_message(error.to_string());
            return Ok(());
        }
    };
    let work_snapshot = match load(&begun.work) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            app.picker_message(error.to_string());
            return Ok(());
        }
    };
    let (before_anchors, _) = read_anchors(&begun.before_root);
    let loaded_change_map = if begun.change_map_state == review_lib::ChangeMapState::Differs {
        begun
            .change_map
            .as_deref()
            .and_then(|dir| dir.parent())
            .and_then(|change_root| {
                map::load(change_root).ok().map(|cmap| {
                    let (canchors, _) = read_anchors(change_root);
                    (cmap, canchors)
                })
            })
    } else {
        None
    };
    let review = Review::new(begun.branch, begun.change, before, before_anchors).with_change_map(
        begun.change_map_state,
        loaded_change_map,
        begun.stale_in_change,
    );
    app.start_review(review, work_snapshot);
    *review_session = Some(ReviewSession {
        work: begun.work.clone(),
    });
    let before_map_dir = begun.before_root.join(".rosetta");
    let prompt = review_lib::review_prompt(
        &begun.work,
        &before_map_dir,
        begun
            .change_map
            .as_deref()
            .filter(|_| begun.change_map_state == review_lib::ChangeMapState::Differs),
    );
    let copied = copy_prompt(terminal, &prompt)?;
    app.copied(&prompt, Paste::Agent, copied);
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PromptLineStyle {
    Plain,
    Dim,
    Bold,
}

fn prompt_lines(prompt: &Prompt) -> Vec<(PromptLineStyle, &str)> {
    let heading = match prompt.paste {
        Paste::Agent => "Copy this to your mapping agent:",
        Paste::Terminal => {
            "Run this in your terminal, then press r and pick the pull request again:"
        }
    };
    let mut lines = vec![
        (PromptLineStyle::Plain, ""),
        (PromptLineStyle::Dim, heading),
        (PromptLineStyle::Plain, ""),
    ];
    for line in prompt.text.split('\n') {
        lines.push((PromptLineStyle::Bold, line));
    }
    lines.push((PromptLineStyle::Plain, ""));
    lines.push((PromptLineStyle::Dim, "Press Esc to go back."));
    lines
}

/// Returns how many terminal rows [`prompt_text`] takes at `width`, up to the ending cursor row.
pub fn prompt_rows(prompt: &Prompt, width: u16) -> u16 {
    let cols = usize::from(width.max(1));
    prompt_lines(prompt)
        .into_iter()
        .fold(0u16, |rows, (_, text)| {
            let line_rows = Line::raw(text).width().div_ceil(cols).max(1);
            rows.saturating_add(u16::try_from(line_rows).unwrap_or(u16::MAX))
        })
}

/// Formats a prompt for printing directly to the normal terminal screen.
pub fn prompt_text(prompt: &Prompt, theme: Theme) -> String {
    let mut out = String::new();
    let mut in_bold = false;
    for (i, (style, text)) in prompt_lines(prompt).into_iter().enumerate() {
        if in_bold && style != PromptLineStyle::Bold {
            out.push_str("\x1b[0m");
            in_bold = false;
        }
        if i > 0 {
            out.push_str("\r\n");
        }
        match style {
            PromptLineStyle::Plain => out.push_str(text),
            PromptLineStyle::Dim => push_dim(&mut out, text, theme),
            PromptLineStyle::Bold => {
                if !in_bold {
                    out.push_str("\x1b[1m");
                    in_bold = true;
                }
                out.push_str(text);
            }
        }
    }
    if in_bold {
        out.push_str("\x1b[0m");
    }
    out.push_str("\r\n");
    out
}

fn push_dim(out: &mut String, text: &str, theme: Theme) {
    if theme.color {
        let _ = write!(out, "\x1b[38;5;243m{text}\x1b[0m");
    } else {
        out.push_str(text);
    }
}

fn copy_prompt(terminal: &mut DefaultTerminal, text: &str) -> io::Result<bool> {
    let backend = terminal.backend_mut();
    backend.write_all(osc52(text).as_bytes())?;
    backend.flush()?;
    Ok(
        clipboard::copy(text, &env::var_os("PATH").unwrap_or_default())
            || clipboard::terminal_copies(|name| env::var(name).ok()),
    )
}

/// The input for a key event in `mode`, or `None` when the key does nothing there.
pub fn input_from_key(key: KeyEvent, mode: &Mode) -> Option<Input> {
    if key.kind == KeyEventKind::Release {
        return None;
    }
    if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
        return Some(Input::Quit);
    }
    match mode {
        Mode::Browse => browse_input(key),
        Mode::Finder(finder) => match finder.mode {
            FinderMode::Insert => finder_insert_input(key),
            FinderMode::Normal => finder_normal_input(key),
        },
        Mode::Picker(_) => picker_input(key),
        Mode::Help(_) => match key.code {
            KeyCode::Char('?') => Some(Input::ToggleHelp),
            KeyCode::Char('q') => Some(Input::Quit),
            _ => Some(Input::Cancel),
        },
        Mode::Prompt(_) => match key.code {
            KeyCode::Esc => Some(Input::Cancel),
            KeyCode::Char('q') => Some(Input::Quit),
            _ => None,
        },
    }
}

fn browse_input(key: KeyEvent) -> Option<Input> {
    if key
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
    {
        return None;
    }
    match key.code {
        KeyCode::Char('j') => Some(Input::Down),
        KeyCode::Char('k') => Some(Input::Up),
        KeyCode::Char('l') => Some(Input::NextLink),
        KeyCode::Char('h') => Some(Input::PrevLink),
        KeyCode::Char('L') => Some(Input::Open),
        KeyCode::Char('H') => Some(Input::Back),
        KeyCode::Char('J') => Some(Input::ScrollDown),
        KeyCode::Char('K') => Some(Input::ScrollUp),
        KeyCode::Char('/') => Some(Input::StartSearch),
        KeyCode::Char('r') => Some(Input::OpenPicker),
        KeyCode::Esc => Some(Input::Cancel),
        KeyCode::Char('d') => Some(Input::ToggleDrift),
        KeyCode::Char('p') => Some(Input::ToggleChangeVersion),
        KeyCode::Char('u') => Some(Input::CopyPrompt),
        KeyCode::Char('?') => Some(Input::ToggleHelp),
        KeyCode::Char('q') => Some(Input::Quit),
        _ => None,
    }
}

fn finder_insert_input(key: KeyEvent) -> Option<Input> {
    match key.code {
        KeyCode::Enter => Some(Input::Confirm),
        KeyCode::Esc => Some(Input::Cancel),
        KeyCode::Backspace => Some(Input::Backspace),
        KeyCode::Char(c)
            if !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
        {
            Some(Input::Char(c))
        }
        _ => None,
    }
}

fn picker_input(key: KeyEvent) -> Option<Input> {
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return match key.code {
            KeyCode::Char('n') => Some(Input::Down),
            KeyCode::Char('p') => Some(Input::Up),
            _ => None,
        };
    }
    match key.code {
        KeyCode::Down => Some(Input::Down),
        KeyCode::Up => Some(Input::Up),
        KeyCode::Enter => Some(Input::Confirm),
        KeyCode::Esc => Some(Input::Cancel),
        KeyCode::Backspace => Some(Input::Backspace),
        KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::ALT) => Some(Input::Char(c)),
        _ => None,
    }
}

fn finder_normal_input(key: KeyEvent) -> Option<Input> {
    if key
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
    {
        return None;
    }
    match key.code {
        KeyCode::Char('j') => Some(Input::Down),
        KeyCode::Char('k') => Some(Input::Up),
        KeyCode::Char('l') => Some(Input::NextLink),
        KeyCode::Char('h') => Some(Input::PrevLink),
        KeyCode::Char('L') => Some(Input::Open),
        KeyCode::Char('i') | KeyCode::Char('/') => Some(Input::StartSearch),
        KeyCode::Esc => Some(Input::Cancel),
        _ => None,
    }
}

/// Formats `text` as an OSC 52 clipboard sequence for the terminal.
pub fn osc52(text: &str) -> String {
    format!("\x1b]52;c;{}\x07", base64(text.as_bytes()))
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = chunk.get(1).copied().unwrap_or(0) as usize;
        let b2 = chunk.get(2).copied().unwrap_or(0) as usize;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHABET[(n >> 18) & 63] as char);
        out.push(ALPHABET[(n >> 12) & 63] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(n >> 6) & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[n & 63] as char
        } else {
            '='
        });
    }
    out
}
