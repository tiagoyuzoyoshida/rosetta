use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const PROGRAMS: &[(&str, &[&str])] = &[
    ("pbcopy", &[]),
    ("wl-copy", &[]),
    ("xclip", &["-selection", "clipboard"]),
    ("xsel", &["--clipboard", "--input"]),
    ("clip.exe", &[]),
];

/// Writes `text` to the first working clipboard program found on `search_path`.
/// Returns whether a program ran and exited with status 0.
pub fn copy(text: &str, search_path: &OsStr) -> bool {
    for &(program, args) in PROGRAMS {
        let Some(path) = find_executable(program, search_path) else {
            continue;
        };
        if run_clipboard(&path, args, text) {
            return true;
        }
    }
    false
}

fn find_executable(program: &str, search_path: &OsStr) -> Option<PathBuf> {
    env::split_paths(search_path)
        .map(|dir| dir.join(program))
        .find(|candidate| is_executable(candidate))
}

#[cfg(unix)]
fn is_executable(path: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;

    fs::metadata(path).is_ok_and(|meta| meta.is_file() && (meta.permissions().mode() & 0o111 != 0))
}

#[cfg(not(unix))]
fn is_executable(path: &std::path::Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_file())
}

fn run_clipboard(path: &std::path::Path, args: &[&str], text: &str) -> bool {
    let Ok(mut child) = Command::new(path)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let write_ok = match child.stdin.take() {
        Some(mut stdin) => stdin.write_all(text.as_bytes()).is_ok(),
        None => false,
    };
    child.wait().is_ok_and(|status| status.success()) && write_ok
}

/// Returns whether the terminal described by `var` writes the clipboard on OSC 52 by default.
///
/// These terminals write the clipboard on OSC 52 by default; others ignore it without saying so,
/// and multiplexers may swallow it.
pub fn terminal_copies(var: impl Fn(&str) -> Option<String>) -> bool {
    let get = |name: &str| var(name).filter(|value| !value.is_empty());
    if ["TMUX", "STY", "ZELLIJ"]
        .iter()
        .any(|name| get(name).is_some())
    {
        return false;
    }
    if get("WT_SESSION").is_some() {
        return true;
    }
    if get("TERM_PROGRAM").is_some_and(|program| matches!(program.as_str(), "ghostty" | "WezTerm"))
    {
        return true;
    }
    get("TERM").is_some_and(|term| {
        matches!(term.as_str(), "xterm-ghostty" | "xterm-kitty")
            || ["alacritty", "foot", "wezterm"].into_iter().any(|prefix| {
                term == prefix
                    || (term.starts_with(prefix)
                        && term.as_bytes().get(prefix.len()) == Some(&b'-'))
            })
    })
}
