use ratatui::style::{Color, Modifier, Style};

use crate::anchor::Status;
use crate::map::Kind;

/// One meaning each (I11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Rose,
    Fresh,
    Stale,
    Broken,
    Keyword,
    Term,
    Link,
    Data,
    Dim,
    Faint,
}

pub const ROLES: [Role; 10] = [
    Role::Rose,
    Role::Fresh,
    Role::Stale,
    Role::Broken,
    Role::Keyword,
    Role::Term,
    Role::Link,
    Role::Data,
    Role::Dim,
    Role::Faint,
];

pub const BG_SELECTION: Color = Color::Rgb(0x26, 0x27, 0x36);
pub const BG_BAR: Color = Color::Rgb(0x22, 0x23, 0x30);
pub const BG_TAG: Color = Color::Rgb(0x34, 0x1A, 0x22);
pub const BG_TAG_DATA: Color = Color::Rgb(0x1A, 0x23, 0x40);

pub const REVIEW_CHANGED_FG: Color = Color::Rgb(0xFF, 0xD2, 0x7A);
pub const REVIEW_CHANGED_BG: Color = Color::Rgb(0x3A, 0x33, 0x24);
pub const REVIEW_ADDED_FG: Color = Color::Rgb(0x8F, 0xE3, 0xA8);
pub const REVIEW_ADDED_BG: Color = Color::Rgb(0x23, 0x40, 0x2E);
pub const REVIEW_REMOVED_FG: Color = Color::Rgb(0xFF, 0x9A, 0x9A);
pub const REVIEW_REMOVED_BG: Color = Color::Rgb(0x40, 0x25, 0x2B);

pub fn color(role: Role) -> Option<Color> {
    Some(match role {
        Role::Rose => Color::Rgb(0xE0, 0x07, 0x15),
        Role::Fresh => Color::Indexed(114),
        Role::Stale => Color::Indexed(221),
        Role::Broken => Color::Indexed(208),
        Role::Keyword => Color::Rgb(0xA7, 0x79, 0xE9),
        Role::Term => return None,
        Role::Link => Color::Rgb(0xF0, 0x44, 0x3E),
        Role::Data => Color::Rgb(0x4A, 0x7D, 0xFF),
        Role::Dim => Color::Indexed(243),
        Role::Faint => Color::Indexed(238),
    })
}

pub fn status_role(status: Status) -> Role {
    match status {
        Status::Fresh => Role::Fresh,
        Status::Pending => Role::Dim,
        Status::Stale => Role::Stale,
        Status::Broken => Role::Broken,
    }
}

pub fn status_mark(status: Status) -> &'static str {
    match status {
        Status::Fresh => "✓",
        Status::Pending => "◌",
        Status::Stale => "~",
        Status::Broken => "✗",
    }
}

pub fn status_words(status: Status) -> &'static str {
    match status {
        Status::Fresh => "up to date",
        Status::Pending => "not finished",
        Status::Stale => "out of date",
        Status::Broken => "broken",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub color: bool,
}

impl Theme {
    /// `color` is false when `NO_COLOR` is present and not empty.
    pub fn from_no_color(value: Option<&std::ffi::OsStr>) -> Theme {
        Theme {
            color: value.is_none_or(|value| value.is_empty()),
        }
    }

    pub fn from_env() -> Theme {
        Theme::from_no_color(std::env::var_os("NO_COLOR").as_deref())
    }

    /// The style of `role`, or `Style::default()` (with semantic modifiers kept) without color.
    pub fn style(self, role: Role) -> Style {
        let base = match (self.color, color(role)) {
            (true, Some(fg)) => Style::default().fg(fg),
            _ => Style::default(),
        };
        match role {
            Role::Keyword => base.add_modifier(Modifier::BOLD),
            Role::Term => base.add_modifier(Modifier::ITALIC),
            Role::Data if !self.color => base.add_modifier(Modifier::UNDERLINED),
            _ => base,
        }
    }

    pub fn link_style(self, kind: Option<Kind>, highlighted: bool) -> Style {
        let role = if kind == Some(Kind::Data) {
            Role::Data
        } else {
            Role::Link
        };
        if !highlighted {
            return self.style(role);
        }
        self.style(role)
            .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
    }

    pub fn cursor_style(self) -> Style {
        if self.color {
            Style::default().bg(BG_SELECTION)
        } else {
            Style::default().add_modifier(Modifier::REVERSED)
        }
    }
}
