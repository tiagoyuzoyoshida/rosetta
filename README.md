<div align="center">
  <h1>
    <img src="docs/logo.png" alt="" width="126">
    <br>Rosetta
  </h1>
  <p>
    Navigate and understand any codebase in natural language.
  </p>
  <p>
    <a href="#philosophy">Philosophy</a> ·
    <a href="#how-it-works">How it works</a> ·
    <a href="#install">Install</a> ·
    <a href="#use">Use</a> ·
    <a href="#review-changes">Review changes</a> ·
    <a href="#commands">Commands</a> ·
    <a href="#keys">Keys</a> ·
    <a href="#customize">Customize</a>
  </p>
</div>


## Philosophy

- **Read in the problem domain**: Every system is described in the words of its domain, never of its code.
- **Expertise amplified**: Rosetta is not a teaching tool. It is built to leverage knowledge.
- **Any level of abstraction**: Zoom to the level of detail desired.
- **Transferable**: No matter the codebase, Rosetta's structure is the same.
- **Agent-agnostic**: Rosetta has no AI inside. Any coding agent can write the map.

## How it works

Your coding agent surveys the repository and plans the map. On larger codebases, it splits the map into areas and writes them in parallel with subagents. Rosetta then checks every page against the code.

The map is written in English, with syntax highlighting for its three building blocks:

- **Data**: what the system works with.
- **Operations**: what it does with that data.
- **Control**: the conditions, loops, and events that decide when operations run.

Each page is tied to the lines of code it describes, so Rosetta knows when one is out of date.

## Install

Rosetta runs on Linux and macOS.

```bash
curl -fsSL https://raw.githubusercontent.com/tiagoyuzoyoshida/rosetta/main/install.sh | sh
```

This puts `rosetta` in `~/.local/bin`.

## Use

**Map a repository.** In the repository, run:

```bash
rosetta init
```

Rosetta copies a one-line prompt to your clipboard and opens. Paste the prompt into your coding agent, then watch the map appear as the agent writes it.

**Read the map.** In a mapped repository, run:

```bash
rosetta
```

**Keep it up to date.** Press `u` and paste the prompt into your agent.

## Review changes

Agents write code faster than anyone can read it. Rosetta lets you keep up.

A diff tells you which lines changed. Rosetta tells you what the system does now: the change appears on the pages you already know, with what was removed crossed out and what is new right beside it. Start from what the change touches, and go as deep as you need.

Press `r`, pick your staged changes, a branch, or a pull request by its number (`#123`), and paste the copied prompt into your agent. Your files and branches stay as they are.

## Commands

| Command | What it does |
|---|---|
| `rosetta` | Open the map. |
| `rosetta init` | Start a map: copy the prompt for your coding agent and follow its progress. |
| `rosetta update` | Update to the latest release. |

## Keys

| Key | Action |
|---|---|
| `j` `k` | Next and previous line |
| `h` `l` | Previous and next link on the line |
| `L` | Enter the highlighted link |
| `H` | Go back |
| `/` | Find anything; type `.` to see everything below this page |
| `u` | Copy the prompt that asks your agent to update the map |
| `r` | Review a change |
| `?` | All keys |
| `q` | Quit |

## Customize

You can change how your agent writes the map. Its instructions are text files in this repository, so you edit them and build `rosetta` yourself. You need [Rust](https://rustup.rs).

### 1. Get the code

```bash
git clone https://github.com/tiagoyuzoyoshida/rosetta.git
cd rosetta
```

### 2. Edit the instructions

Open `assets/SKILL.md` in any text editor. It tells the agent how to work and how to write. Most preferences belong in its section **4. Rules**, such as how long a page is, how much detail it has, and which words it uses. Each rule is one line of English, so add, change, or remove lines. For example:

```markdown
- **Short flows**: no entry point or operation has more than five top-level steps; move the rest into operations it links.
```

Leave `assets/FORMAT.md` as it is unless you also want to change the code. It describes how the map's files are laid out, and `rosetta` checks that layout.

### 3. Build and install

```bash
cargo install --locked --force --path . --root ~/.local
```

This puts your version in `~/.local/bin`, in place of the official one if you installed it. To check that your change is there, run `rosetta spec`, which prints the instructions your agent gets.

Your version is used the next time your agent maps or updates a repository. Maps you already have stay as they are until then.

### Updating your version

Don't run `rosetta update`: it replaces your version with the official one. Commit your edits, then get the latest code and build again:

```bash
git pull --rebase
cargo install --locked --force --path . --root ~/.local
```
