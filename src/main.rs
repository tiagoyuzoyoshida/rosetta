use std::io::{ErrorKind, IsTerminal};
use std::path::Path;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use rosetta::agent::{self, parse_lines};
use rosetta::anchor::{hash_span, LineSpan};
use rosetta::map::{self, LoadError};
use rosetta::setup::{
    self,
    update::{Curl, Outcome},
};
use rosetta::tui::{self, app::MAP_PROMPT, rose, style::Theme, TuiError};

#[derive(Parser)]
#[command(name = "rosetta", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Create an empty .rosetta/ map in the current directory
    Init,
    /// Print the map format and the agent skill
    Spec,
    /// Print the SHA-256 that anchors an inclusive line span of a file
    Hash {
        file: String,
        #[arg(long, value_parser = parse_lines)]
        lines: LineSpan,
    },
    /// Write or remove a page's source line spans in .rosetta/anchors.json
    Anchor {
        id: String,
        spans: Vec<String>,
        #[arg(long)]
        remove: bool,
    },
    /// Summarize the repository and suggest a mapping plan size
    Survey,
    /// Check the skeleton and .rosetta/swarm.md, and print one prompt per worker
    Swarm,
    /// Report every page's drift, problems, orphans, and unmapped directories
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Check the map against the code; exit 1 on any drift or problem
    Verify {
        #[arg(long)]
        area: Option<String>,
    },
    /// Find pages whose name or summary matches a query
    Find {
        query: String,
        #[arg(long)]
        json: bool,
    },
    /// Show one page, its links, and its anchored code ranges
    Show {
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Update rosetta to the latest release
    Update,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let Some(command) = cli.command else {
        return in_repo(|repo_root| open_tui(repo_root, false));
    };
    match command {
        Command::Init => in_repo(init),
        Command::Spec => {
            print!("{}", rosetta::assets::spec_text());
            ExitCode::SUCCESS
        }
        Command::Hash { file, lines } => {
            in_repo(|repo_root| match hash_span(repo_root, &file, lines) {
                Ok(hex) => {
                    println!("{hex}");
                    ExitCode::SUCCESS
                }
                Err(reason) => {
                    eprintln!("rosetta: {file}: {reason}");
                    ExitCode::FAILURE
                }
            })
        }
        Command::Anchor { id, spans, remove } => in_repo(|repo_root| match map::load(repo_root) {
            Ok(loaded) => match agent::anchor(repo_root, &loaded, &id, &spans, remove) {
                Ok(output) => {
                    print!("{output}");
                    ExitCode::SUCCESS
                }
                Err(message) => {
                    eprintln!("rosetta anchor: {message}");
                    ExitCode::from(2)
                }
            },
            Err(error) => load_failed(&error),
        }),
        Command::Survey => match std::env::current_dir() {
            Ok(repo_root) => match std::fs::read_dir(&repo_root) {
                Ok(_) => {
                    let (output, lines) = agent::survey_report(&repo_root);
                    print!("{output}");
                    if let Some(marker) =
                        rosetta::swarm::survey_marker(&repo_root, &std::env::temp_dir())
                    {
                        let _ = std::fs::write(marker, format!("{lines}\n"));
                    }
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("rosetta: cannot read current directory: {error}");
                    ExitCode::from(2)
                }
            },
            Err(error) => {
                eprintln!("rosetta: cannot read current directory: {error}");
                ExitCode::from(2)
            }
        },
        Command::Swarm => in_repo(|repo_root| match agent::check(repo_root) {
            Ok(checked) => {
                let (output, ready) = agent::swarm(repo_root, &checked);
                print!("{output}");
                if ready {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                }
            }
            Err(error) => load_failed(&error),
        }),
        Command::Status { json } => in_repo(|repo_root| match agent::check(repo_root) {
            Ok(checked) => {
                let output = if json {
                    agent::status_json(&checked)
                } else {
                    agent::status_human(&checked)
                };
                print!("{output}");
                ExitCode::SUCCESS
            }
            Err(error) => load_failed(&error),
        }),
        Command::Verify { area } => in_repo(|repo_root| match agent::check(repo_root) {
            Ok(checked) => {
                let verdict = match area {
                    Some(area) => match agent::verify_area(&checked, &checked.anchors, &area) {
                        Ok(verdict) => verdict,
                        Err(message) => {
                            eprintln!("rosetta verify: {message}");
                            return ExitCode::from(2);
                        }
                    },
                    None => agent::verify(&checked),
                };
                print!("{}", verdict.report);
                if verdict.passed {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                }
            }
            Err(error) => load_failed(&error),
        }),
        Command::Find { query, json } => in_repo(|repo_root| match map::load(repo_root) {
            Ok(loaded) => {
                let (matched, output) = if json {
                    agent::find_json(&loaded, &query)
                } else {
                    agent::find_human(&loaded, &query)
                };
                print!("{output}");
                if matched {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                }
            }
            Err(error) => load_failed(&error),
        }),
        Command::Show { id, json } => in_repo(|repo_root| match agent::check(repo_root) {
            Ok(checked) => {
                let output = if json {
                    agent::show_json(&checked, &id)
                } else {
                    agent::show_human(&checked, &id)
                };
                match output {
                    Some(text) => {
                        print!("{text}");
                        ExitCode::SUCCESS
                    }
                    None => {
                        eprintln!("rosetta: unknown page \"{id}\"");
                        ExitCode::FAILURE
                    }
                }
            }
            Err(error) => load_failed(&error),
        }),
        Command::Update => update(),
    }
}

fn init(repo_root: &Path) -> ExitCode {
    let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    match setup::init(repo_root) {
        Ok(()) => {
            if let Some(marker) = rosetta::swarm::survey_marker(repo_root, &std::env::temp_dir()) {
                let _ = std::fs::remove_file(marker);
            }
            if interactive {
                open_tui(repo_root, true)
            } else {
                println!("initialized .rosetta/");
                println!();
                println!("Send this to your mapping agent:");
                println!("  {MAP_PROMPT}");
                ExitCode::SUCCESS
            }
        }
        Err(error) if error.kind() == ErrorKind::AlreadyExists && interactive => {
            open_tui(repo_root, true)
        }
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            eprintln!("rosetta: .rosetta/ already exists");
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("rosetta: cannot initialize .rosetta/: {error}");
            ExitCode::FAILURE
        }
    }
}

fn open_tui(repo_root: &Path, copy_map_prompt: bool) -> ExitCode {
    match tui::run(repo_root, copy_map_prompt) {
        Ok(()) => ExitCode::SUCCESS,
        Err(TuiError::Load(LoadError::NotInitialized)) => {
            print_start_message();
            ExitCode::SUCCESS
        }
        Err(error @ TuiError::Load(_)) => {
            eprintln!("rosetta: {error}");
            ExitCode::from(2)
        }
        Err(error @ TuiError::Terminal(_)) => {
            eprintln!("rosetta: {error}");
            ExitCode::FAILURE
        }
    }
}

fn print_start_message() {
    let is_tty = std::io::stdout().is_terminal();
    let color = is_tty && Theme::from_env().color;
    let columns = if is_tty {
        usize::from(tui::terminal_columns().unwrap_or(80))
    } else {
        80
    };
    let version = format!("rosetta {}", env!("CARGO_PKG_VERSION"));
    let paragraphs = [
        "No .rosetta/ map here.",
        "Run rosetta init to start. It copies the prompt for your mapping agent and shows the map as the agent writes it.",
    ];
    println!(
        "{}",
        rose::start_message(&version, &paragraphs, columns, color)
    );
}

fn in_repo(run: impl FnOnce(&Path) -> ExitCode) -> ExitCode {
    match std::env::current_dir() {
        Ok(repo_root) => run(&repo_root),
        Err(error) => {
            eprintln!("rosetta: cannot read current directory: {error}");
            ExitCode::FAILURE
        }
    }
}

fn load_failed(error: &rosetta::map::LoadError) -> ExitCode {
    eprintln!("rosetta: {error}");
    ExitCode::from(2)
}

fn update() -> ExitCode {
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => {
            eprintln!("rosetta: cannot find the running binary: {error}");
            return ExitCode::FAILURE;
        }
    };
    let result = setup::update::update(
        &Curl,
        &exe,
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    match result {
        Ok(Outcome::AlreadyCurrent { version }) => {
            println!("rosetta is already up to date ({version})");
            ExitCode::SUCCESS
        }
        Ok(Outcome::Updated { from, to }) => {
            println!("updated rosetta {from} -> {to}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("rosetta: {error}");
            ExitCode::FAILURE
        }
    }
}
