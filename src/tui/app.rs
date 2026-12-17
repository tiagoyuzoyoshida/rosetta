use std::time::{Duration, Instant};

use super::finder::{Finder, FinderMode};
use super::load::Snapshot;
pub use super::review::{Picker, PickerEntry, Review};
use super::view::{self, Item, Rollup, Target, View};
use crate::anchor::Status;
use crate::map::{inline, Area, Graph, Inline, System};
use crate::review::{Change, Flag};

pub const HOLD_WINDOW: Duration = Duration::from_millis(700);
const HOLD_MIN_TIMEOUT: Duration = Duration::from_millis(100);
const HOLD_MAX_TIMEOUT: Duration = Duration::from_millis(500);
pub const MESSAGE_TIME: Duration = Duration::from_secs(3);
pub const ACTIVE_TIME: Duration = Duration::from_secs(10);
pub const WRITING_TIME: Duration = Duration::from_secs(120);
const SPINNER_FRAMES: [char; 10] = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏'];
pub const MAP_PROMPT: &str =
    "Run the command `rosetta spec` and follow its instructions to map this repository, launching subagents where it says to.";
pub const UPDATE_PROMPT: &str =
    "Run the command `rosetta spec` and follow its instructions to update the map.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelpState {
    pub last_press: Instant,
    pub interval: Option<Duration>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paste {
    Agent,
    Terminal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub paste: Paste,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Browse,
    Finder(Finder),
    Picker(Picker),
    Help(HelpState),
    Prompt(Prompt),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Down,
    Up,
    NextLink,
    PrevLink,
    Open,
    Back,
    ScrollDown,
    ScrollUp,
    StartSearch,
    OpenPicker,
    Char(char),
    Backspace,
    Confirm,
    Cancel,
    ToggleDrift,
    ToggleChangeVersion,
    CopyPrompt,
    ToggleHelp,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapState {
    Matches,
    Drifted,
    Writing,
    Unfinished,
    Problems(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Continue,
    CopyPrompt(&'static str),
    OpenPicker,
    Begin(String),
    LeaveReview,
    Quit,
}

/// One screen of the path, with the reader's place on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub target: Target,
    /// An index into the visible items of the screen.
    pub cursor: usize,
    /// An index into the links of `items[cursor]`.
    pub link: usize,
    pub scroll: u16,
}

impl Frame {
    fn new(target: Target) -> Frame {
        Frame {
            target,
            cursor: 0,
            link: 0,
            scroll: 0,
        }
    }
}

/// The TUI state: a path of screens, the cursor on each, and the modal state around it.
/// It does no I/O.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    snapshot: Snapshot,
    rollup: Rollup,
    /// Never empty: the first frame is the system.
    path: Vec<Frame>,
    drift_only: bool,
    mode: Mode,
    message: Option<(String, Instant)>,
    last_change: Option<Instant>,
    started_at: Instant,
    now_frame: Instant,
    review: Option<Review>,
    map_prompt_copied: bool,
}

impl App {
    pub fn new(snapshot: Snapshot) -> App {
        let now = Instant::now();
        App {
            rollup: view::rollup(&snapshot),
            snapshot,
            path: vec![Frame::new(Target::System)],
            drift_only: false,
            mode: Mode::Browse,
            message: None,
            last_change: None,
            started_at: now,
            now_frame: now,
            review: None,
            map_prompt_copied: false,
        }
    }

    pub fn new_review(snapshot: Snapshot, mut review: Review) -> App {
        let now = Instant::now();
        review.update(&snapshot);
        App {
            rollup: view::rollup(&snapshot),
            snapshot,
            path: vec![Frame::new(Target::Review)],
            drift_only: false,
            mode: Mode::Browse,
            message: None,
            last_change: None,
            started_at: now,
            now_frame: now,
            review: Some(review),
            map_prompt_copied: false,
        }
    }

    pub fn review(&self) -> Option<&Review> {
        self.review.as_ref()
    }

    pub fn open_picker(&mut self, entries: Vec<PickerEntry>, nothing_staged: bool) {
        self.mode = Mode::Picker(Picker::new(entries, nothing_staged));
    }

    pub fn picker_message(&mut self, text: impl Into<String>) {
        if let Mode::Picker(picker) = &mut self.mode {
            picker.message = Some(text.into());
        }
    }

    pub fn start_review(&mut self, mut review: Review, work_snapshot: Snapshot) {
        review.update(&work_snapshot);
        self.rollup = view::rollup(&work_snapshot);
        self.snapshot = work_snapshot;
        self.path = vec![Frame::new(Target::Review)];
        self.drift_only = false;
        self.mode = Mode::Browse;
        self.message = None;
        self.last_change = None;
        self.review = Some(review);
    }

    pub fn set_review_check(&mut self, flags: Option<Vec<Flag>>) {
        if let Some(review) = &mut self.review {
            review.set_check(flags);
        }
    }

    pub fn set_review_written(
        &mut self,
        written: Option<std::collections::HashMap<String, String>>,
    ) {
        if let Some(review) = &mut self.review {
            review.set_written(written);
        }
    }

    pub fn leave_review(&mut self, snapshot: Snapshot) {
        self.review = None;
        self.rollup = view::rollup(&snapshot);
        self.snapshot = snapshot;
        self.path = vec![Frame::new(Target::System)];
        self.drift_only = false;
        self.mode = Mode::Browse;
        self.message = None;
        self.last_change = None;
    }

    pub fn handle(&mut self, input: Input) -> Action {
        if input == Input::Quit {
            return Action::Quit;
        }
        match self.mode {
            Mode::Browse => return self.handle_browse(input),
            Mode::Finder(_) => self.handle_finder(input),
            Mode::Picker(_) => return self.handle_picker(input),
            Mode::Help(_) => self.mode = Mode::Browse,
            Mode::Prompt(_) => self.mode = Mode::Browse,
        }
        Action::Continue
    }

    pub fn press_help(&mut self, now: Instant) {
        match &mut self.mode {
            Mode::Browse => {
                self.mode = Mode::Help(HelpState {
                    last_press: now,
                    interval: None,
                });
            }
            Mode::Help(state) => {
                let elapsed = now.saturating_duration_since(state.last_press);
                if elapsed <= HOLD_WINDOW {
                    state.interval = Some(elapsed);
                    state.last_press = now;
                } else {
                    self.mode = Mode::Browse;
                }
            }
            Mode::Finder(_) | Mode::Picker(_) | Mode::Prompt(_) => {}
        }
    }

    pub fn tick(&mut self, now: Instant) {
        self.now_frame = now;
        if let Some((_, set_at)) = &self.message {
            if now.saturating_duration_since(*set_at) > MESSAGE_TIME {
                self.message = None;
            }
        }
        let Mode::Help(state) = &self.mode else {
            return;
        };
        let timeout = match state.interval {
            Some(interval) => (interval * 2).clamp(HOLD_MIN_TIMEOUT, HOLD_MAX_TIMEOUT),
            None => HOLD_WINDOW,
        };
        if now.saturating_duration_since(state.last_press) > timeout {
            self.mode = Mode::Browse;
        }
    }

    /// Replaces the map. The path is kept by target, cut at the first screen that no
    /// longer exists, and every cursor is clamped.
    pub fn reload(&mut self, snapshot: Snapshot, now: Instant) {
        self.now_frame = now;
        let old_passed = self.snapshot.passes();
        let new_passed = snapshot.passes();
        if snapshot.map != self.snapshot.map
            || snapshot.anchors != self.snapshot.anchors
            || snapshot.survey != self.snapshot.survey
        {
            self.last_change = Some(now);
        }
        if !old_passed && new_passed && self.last_change.is_some() {
            self.message = Some(("the map is ready".to_string(), now));
        }
        self.rollup = view::rollup(&snapshot);
        self.snapshot = snapshot;
        if let Some(review) = &mut self.review {
            review.update(&self.snapshot);
        }
        let path = std::mem::take(&mut self.path);
        self.path = self.surviving(path);
        self.clamp_cursors();
        match std::mem::replace(&mut self.mode, Mode::Browse) {
            Mode::Browse => {}
            Mode::Finder(mut finder) => {
                let view = self.view();
                if !view.exists(&finder.origin) {
                    finder.origin = self.target().clone();
                }
                finder.recompute(&view);
                self.mode = Mode::Finder(finder);
            }
            Mode::Picker(picker) => {
                self.mode = Mode::Picker(picker);
            }
            Mode::Help(state) => {
                self.mode = Mode::Help(state);
            }
            Mode::Prompt(prompt) => {
                self.mode = Mode::Prompt(prompt);
            }
        }
    }

    pub fn view(&self) -> View<'_> {
        View::new(&self.snapshot, &self.rollup)
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn path(&self) -> &[Frame] {
        &self.path
    }

    pub fn frame(&self) -> &Frame {
        self.path.last().expect("the path always holds the system")
    }

    pub fn target(&self) -> &Target {
        &self.frame().target
    }

    pub fn cursor(&self) -> usize {
        self.frame().cursor
    }

    pub fn link(&self) -> usize {
        self.frame().link
    }

    pub fn scroll(&self) -> u16 {
        self.frame().scroll
    }

    /// The visible items of the current screen.
    pub fn items(&self) -> Vec<Item> {
        self.view().items(self.target(), self.drift_only)
    }

    pub fn drift_only(&self) -> bool {
        self.drift_only
    }

    pub fn mode(&self) -> &Mode {
        &self.mode
    }

    pub fn message(&self) -> Option<&str> {
        self.message.as_ref().map(|(text, _)| text.as_str())
    }

    pub fn message_remaining(&self, now: Instant) -> Option<Duration> {
        let (_, set_at) = self.message.as_ref()?;
        Some(MESSAGE_TIME.saturating_sub(now.saturating_duration_since(*set_at)))
    }

    pub fn agent_active(&self, now: Instant) -> bool {
        self.snapshot.is_studying()
            || (!self.snapshot.passes()
                && self
                    .last_change
                    .is_some_and(|at| now.saturating_duration_since(at) <= ACTIVE_TIME))
    }

    pub fn is_writing(&self, now: Instant) -> bool {
        !self.snapshot.passes()
            && self
                .last_change
                .is_some_and(|at| now.saturating_duration_since(at) <= WRITING_TIME)
    }

    pub fn map_state(&self) -> MapState {
        if self.snapshot.passes() {
            return MapState::Matches;
        }
        if self.snapshot.report.count(Status::Stale) > 0
            || self.snapshot.report.count(Status::Broken) > 0
        {
            return MapState::Drifted;
        }
        if self.is_writing(self.now_frame) {
            return MapState::Writing;
        }
        let unnamed_or_empty = self.snapshot.map.system.as_ref().is_some_and(|sys| {
            system_area_links(sys).into_iter().any(|(_, target)| {
                self.snapshot
                    .map
                    .areas
                    .iter()
                    .find(|a| a.id == target)
                    .is_none_or(|area| !subtree_has_page(&self.snapshot, area))
            })
        });
        if self.snapshot.map.swarm.is_some()
            || !self.snapshot.report.unanchored.is_empty()
            || unnamed_or_empty
        {
            return MapState::Unfinished;
        }
        MapState::Problems(
            self.snapshot.problem_count
                + self.snapshot.report.orphans.len()
                + self.snapshot.unmapped.len(),
        )
    }

    pub fn resume_writing(&mut self, age: Duration, now: Instant) {
        if self.snapshot.map.is_waiting()
            && self.snapshot.map.areas.is_empty()
            && self.snapshot.map.data.is_empty()
        {
            return;
        }
        if age <= WRITING_TIME {
            if let Some(at) = now.checked_sub(age) {
                self.last_change = Some(at);
            }
        }
    }

    pub fn idle_for(&self, now: Instant) -> Option<Duration> {
        if self.snapshot.passes() || self.snapshot.is_studying() {
            return None;
        }
        let last = self.last_change?;
        let elapsed = now.saturating_duration_since(last);
        (elapsed >= WRITING_TIME).then_some(elapsed)
    }

    pub fn now_frame(&self) -> Instant {
        self.now_frame
    }

    pub fn spinner_frame(&self, now: Instant) -> Option<char> {
        if !self.agent_active(now) {
            return None;
        }
        let anchor = self.last_change.unwrap_or(self.started_at);
        let step = (now.saturating_duration_since(anchor).as_millis() / 100) as usize;
        Some(SPINNER_FRAMES[step % SPINNER_FRAMES.len()])
    }

    pub fn problem_count(&self) -> usize {
        self.snapshot.problem_count
    }

    pub fn unmapped(&self) -> &[String] {
        &self.snapshot.unmapped
    }

    /// The rolled-up status of the current screen.
    pub fn status(&self) -> Status {
        self.view().status(self.target())
    }

    /// Procedures by their own status: (fresh, stale, broken).
    pub fn summary(&self) -> (usize, usize, usize) {
        self.view().summary()
    }

    /// The path segments of the title bar.
    pub fn title(&self) -> Vec<String> {
        let view = self.view();
        self.path
            .iter()
            .map(|frame| match &frame.target {
                Target::Removed(id) => self
                    .review
                    .as_ref()
                    .and_then(|r| Graph::new(r.before()).procedure(id))
                    .map_or_else(String::new, |p| p.name.clone()),
                target => view
                    .node(target)
                    .map_or_else(String::new, |node| node.name.into_owned()),
            })
            .collect()
    }

    pub fn map_prompt_copied(&self) -> bool {
        self.map_prompt_copied
    }

    /// Copies `MAP_PROMPT` and sets the status message when the map is still waiting.
    pub fn copy_waiting_prompt(&mut self) -> Action {
        if !self.snapshot.map.is_waiting() {
            return Action::Continue;
        }
        self.set_prompt_copied_message();
        Action::CopyPrompt(MAP_PROMPT)
    }

    pub fn copied(&mut self, text: &str, paste: Paste, copied: bool) {
        if copied {
            if text == MAP_PROMPT {
                self.map_prompt_copied = true;
            }
            let message = match paste {
                Paste::Agent => "prompt copied · paste it to your agent",
                Paste::Terminal => "command copied · run it in your terminal",
            };
            self.set_message(message);
            return;
        }
        self.message = None;
        self.mode = Mode::Prompt(Prompt {
            paste,
            text: text.to_string(),
        });
    }

    pub fn set_message(&mut self, text: impl Into<String>) {
        self.message = Some((text.into(), Instant::now()));
    }

    fn set_prompt_copied_message(&mut self) {
        self.set_message("prompt copied · paste it to your agent");
    }

    fn frame_mut(&mut self) -> &mut Frame {
        self.path
            .last_mut()
            .expect("the path always holds the system")
    }

    fn handle_browse(&mut self, input: Input) -> Action {
        if *self.target() == Target::Review {
            return self.handle_review_browse(input);
        }
        match input {
            Input::Down => self.move_cursor(true),
            Input::Up => self.move_cursor(false),
            Input::NextLink => self.move_link(true),
            Input::PrevLink => self.move_link(false),
            Input::Open => self.open_selected(),
            Input::Back => {
                if self.path.len() > 1 {
                    self.path.pop();
                }
            }
            Input::ScrollDown => {
                let frame = self.frame_mut();
                frame.scroll = frame.scroll.saturating_add(1);
            }
            Input::ScrollUp => {
                let frame = self.frame_mut();
                frame.scroll = frame.scroll.saturating_sub(1);
            }
            Input::StartSearch => {
                let finder = Finder::new(self.target().clone(), &self.view());
                self.mode = Mode::Finder(finder);
            }
            Input::OpenPicker => {
                if self.review.is_none() {
                    return Action::OpenPicker;
                }
            }
            Input::ToggleDrift => {
                self.drift_only = !self.drift_only;
                self.clamp_cursors();
            }
            Input::CopyPrompt => {
                if self.snapshot.map.is_waiting() {
                    return self.copy_waiting_prompt();
                }
                self.set_prompt_copied_message();
                return Action::CopyPrompt(UPDATE_PROMPT);
            }
            Input::ToggleHelp => self.press_help(Instant::now()),
            Input::ToggleChangeVersion
            | Input::Char(_)
            | Input::Backspace
            | Input::Confirm
            | Input::Cancel
            | Input::Quit => {}
        }
        Action::Continue
    }

    fn handle_review_browse(&mut self, input: Input) -> Action {
        match input {
            Input::Down => {
                if let Some(review) = &mut self.review {
                    review.move_cursor(true);
                }
            }
            Input::Up => {
                if let Some(review) = &mut self.review {
                    review.move_cursor(false);
                }
            }
            Input::NextLink | Input::PrevLink => {}
            Input::Open => {
                let target = self
                    .review
                    .as_ref()
                    .and_then(|review| review.selected())
                    .map(|row| Target::Procedure(row.id.clone()));
                if let Some(target) = target {
                    if self.view().exists(&target) {
                        self.open_canonical(&target);
                    }
                }
            }
            Input::StartSearch => {
                let finder = Finder::new(self.target().clone(), &self.view());
                self.mode = Mode::Finder(finder);
            }
            Input::Cancel => return Action::LeaveReview,
            Input::ToggleChangeVersion => {
                if let Some(review) = &mut self.review {
                    review.toggle_change_version();
                }
            }
            Input::ToggleHelp => self.press_help(Instant::now()),
            Input::OpenPicker
            | Input::Back
            | Input::ScrollDown
            | Input::ScrollUp
            | Input::ToggleDrift
            | Input::CopyPrompt
            | Input::Char(_)
            | Input::Backspace
            | Input::Confirm
            | Input::Quit => {}
        }
        Action::Continue
    }

    fn handle_picker(&mut self, input: Input) -> Action {
        let Mode::Picker(mut picker) = std::mem::replace(&mut self.mode, Mode::Browse) else {
            return Action::Continue;
        };
        match input {
            Input::Down => picker.move_selection(true),
            Input::Up => picker.move_selection(false),
            Input::Char(c) => picker.push_char(c),
            Input::Backspace => picker.pop_char(),
            Input::Cancel => return Action::Continue,
            Input::Confirm => {
                if let Some(query) = picker.chosen_query() {
                    self.mode = Mode::Picker(picker);
                    return Action::Begin(query);
                }
            }
            _ => {}
        }
        self.mode = Mode::Picker(picker);
        Action::Continue
    }

    fn handle_finder(&mut self, input: Input) {
        let Mode::Finder(mut finder) = std::mem::replace(&mut self.mode, Mode::Browse) else {
            return;
        };
        let teleport = match finder.mode {
            FinderMode::Insert => match input {
                Input::Char(c) => {
                    finder.push_char(c, &self.view());
                    None
                }
                Input::Backspace => {
                    finder.pop_char(&self.view());
                    None
                }
                Input::Confirm => finder.selected().map(|r| r.target.clone()),
                Input::Cancel => {
                    finder.mode = FinderMode::Normal;
                    None
                }
                _ => None,
            },
            FinderMode::Normal => match input {
                Input::Down => {
                    finder.move_selection(true);
                    None
                }
                Input::Up => {
                    finder.move_selection(false);
                    None
                }
                Input::NextLink => {
                    finder.expand(&self.view());
                    None
                }
                Input::PrevLink => {
                    finder.collapse(&self.view());
                    None
                }
                Input::Open | Input::Confirm => finder.selected().map(|r| r.target.clone()),
                Input::StartSearch => {
                    finder.mode = FinderMode::Insert;
                    None
                }
                Input::Cancel => return,
                _ => None,
            },
        };
        if let Some(target) = teleport {
            self.open_canonical(&target);
            return;
        }
        self.mode = Mode::Finder(finder);
    }

    fn move_cursor(&mut self, forward: bool) {
        let count = self.items().len();
        let frame = self.frame_mut();
        let cursor = if forward {
            (frame.cursor + 1).min(count.saturating_sub(1))
        } else {
            frame.cursor.saturating_sub(1)
        };
        if cursor != frame.cursor {
            frame.cursor = cursor;
            frame.link = 0;
        }
    }

    fn move_link(&mut self, forward: bool) {
        let link_count = self
            .items()
            .get(self.cursor())
            .map_or(0, |item| item.links.len());
        let frame = self.frame_mut();
        if link_count == 0 {
            frame.link = 0;
            return;
        }
        frame.link = if forward {
            (frame.link + 1).min(link_count.saturating_sub(1))
        } else {
            frame.link.saturating_sub(1)
        };
    }

    fn open_selected(&mut self) {
        let items = self.items();
        let Some(item) = items.get(self.cursor()) else {
            return;
        };
        let Some(target) = item.opens(self.link()).cloned() else {
            return;
        };
        self.path.push(Frame::new(target));
    }

    fn open_canonical(&mut self, target: &Target) {
        let canonical = self.view().canonical_path(target);
        if self.review.is_some() {
            let mut path = vec![Frame::new(Target::Review)];
            if *target != Target::Review {
                path.extend(canonical.into_iter().skip(1).map(Frame::new));
            }
            self.path = path;
        } else {
            self.path = canonical.into_iter().map(Frame::new).collect();
        }
    }

    /// The prefix of `path` whose screens still exist.
    fn surviving(&self, path: Vec<Frame>) -> Vec<Frame> {
        let view = self.view();
        let mut kept: Vec<Frame> = Vec::new();
        for frame in path {
            let exists = match &frame.target {
                Target::Removed(id) => self
                    .review
                    .as_ref()
                    .is_some_and(|r| r.change_of(id) == Some(Change::Removed)),
                other => view.exists(other),
            };
            if !exists {
                break;
            }
            kept.push(frame);
        }
        if kept.is_empty() {
            let root = if self.review.is_some() {
                Target::Review
            } else {
                Target::System
            };
            kept.push(Frame::new(root));
        }
        kept
    }

    fn clamp_cursors(&mut self) {
        let view = View::new(&self.snapshot, &self.rollup);
        for frame in &mut self.path {
            let items = view.items(&frame.target, self.drift_only);
            frame.cursor = frame.cursor.min(items.len().saturating_sub(1));
            let link_count = items.get(frame.cursor).map_or(0, |item| item.links.len());
            frame.link = frame.link.min(link_count.saturating_sub(1));
        }
    }
}

pub(super) fn area_has_page(snapshot: &Snapshot, area: &Area) -> bool {
    let data_file = format!(".rosetta/data/{}.md", area.id.replace('/', "-"));
    !area.procedures.is_empty() || snapshot.map.data.iter().any(|p| p.file == data_file)
}

pub(super) fn subtree_has_page(snapshot: &Snapshot, area: &Area) -> bool {
    area_has_page(snapshot, area) || area.areas.iter().any(|sub| subtree_has_page(snapshot, sub))
}

pub(super) fn system_area_links(system: &System) -> Vec<(String, String)> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for para in &system.paragraphs {
        for run in inline(para) {
            let Inline::Link { text, target } = run else {
                continue;
            };
            if seen.insert(target.clone()) {
                out.push((text, target));
            }
        }
    }
    out
}
