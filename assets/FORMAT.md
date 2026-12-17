# rosetta map format, version 5

The map is the `.rosetta/` directory. People read it, and `rosetta verify` checks it against the code.

The map has three kinds of page, and no labeled lines:

- **Entry points** are where control enters the system from outside (`When …`), with numbered steps.
- **Operations** are what is done to data, named in the domain's own words. An operation that coordinates other operations has numbered steps; one that does one thing has only a summary.
- **Data** is what the system holds and passes along, with a one-sentence summary and optional parts that are data themselves.

## 1. Layout

```text
.rosetta/
├── system.md                  the root: what the system is, and its top-level areas
├── areas/<area>.md            a top-level area, holding its entry points and operations
├── areas/<area>/<sub>.md      a sub-area of <area>; areas/<area>.md must exist
├── data/<group>.md            pieces of data, grouped into files as the agent sees fit
├── anchors.json               page ID -> source line spans + SHA-256
└── .rosettaignore             optional: directories that need no mapping
```

A `.rosetta/parts/` directory is the version 2 layout. Rename it to `areas/`.

## 2. IDs and order

- An area ID is its path under `areas/` without `.md`, for example `firewall/connection-tracking`.
- Each path segment is lowercase ASCII letters, digits, and `-`. An area ID cannot be `data`.
- A sub-area needs its parent file: `areas/firewall/connection-tracking.md` requires `areas/firewall.md`.
- An entry point's or operation's ID is `<area ID>/<slug>`. The slug is the `## ` heading in lowercase, with each run of other characters turned into one `-`, and leading and trailing `-` trimmed. `## Filter a packet` in `firewall.md` is `firewall/filter-a-packet`.
- A piece of data's ID is `data/<slug>`, whatever file it is in under `data/`, and must be unique across `data/`.
- Punctuation makes ugly slugs: `## Compose a node's text` is `compose-a-node-s-text`. Write headings without punctuation.
- An entry point lives in the area it is listed in. An operation lives in the file of an area whose entry points reach it; readers never see where it lives, only its ID does.
- Wherever this document, `anchors.json`, or the JSON says procedure or `procedures`, every page (entry point, operation, data) is meant.
- Siblings are ordered by file name, and sections by their order in the file. Name files so that they read in domain order, with a numeric prefix, for example `01-reading.md` and `02-checks.md`. The prefix is part of the ID and appears in `anchors.json`.

## 3. Node files: Structured English

`system.md` and every area file:

```markdown
# Firewall

The firewall decides, packet by packet, whether traffic crosses the network
boundary. It is a stateful firewall in the usual split: Connection tracking
remembers flows already allowed, so most packets never reach the Rules, which
hold the operator's policy. Start with Filter a packet, the path every packet takes.

## Filter a packet

When a [packet](data/packet) arrives on any interface, the firewall lets it pass or drops it.

1. If the packet is malformed:
   1. Drop it and stop.
2. [Look up its connection](firewall/connection-tracking/look-up-a-connection) in the [connection table](data/connection-table).
3. If the connection is established:
   1. Let the packet pass.
4. Otherwise:
   1. [Match it against the rules](firewall/rules/match-the-rules); the first match wins.
   2. If the verdict is accept:
      1. [Remember the connection](firewall/connection-tracking/track-a-connection).
5. Count the packet under its verdict.
```

and in `areas/firewall/connection-tracking.md`:

```markdown
# Connection tracking

Remembers flows already allowed.

## Look up a connection

Finds the packet's [connection](data/connection) in the [connection table](data/connection-table) by its `5-tuple`, expiring flows idle past their timeout.
```

`data/<group>.md`:

```markdown
# Network data

## Packet

An IP packet with its `5-tuple`, as read from the interface.

## Connection table

The flows the firewall has already allowed, keyed by `5-tuple`.

- [Connection](data/connection)

## Connection

One allowed flow: its `5-tuple`, its `TCP state`, and when it was last seen.
```

Rules:

- The first non-blank line is `# <name>`. For the system, `<name>` is the project's own name: the one its README uses, else the one in its manifest, else the repository's folder name; never a description of it. For the system and areas, one or more prose paragraphs follow that say what the node is for and name each child. The system's first sentence says what kind of system it is in the standard terms of its domain, and its top-level areas follow the domain's standard parts, in the domain's own names and order. Where this system departs from the standard shape, the prose says so. Prose describes the system or area in the domain's terms and names each child; it never describes the map's own structure (where operations live, which pages are shared or reused, or why a standard part has no area). A data file's `# <name>` and optional prose before the first `## ` are for agents only and are never shown.
- There are no labeled lines. Any line starting with `Always`, `Why`, `Flow`, or a format-3 label (`Owns`, `Must hold`, `Fails when`, `Effects`, `Takes`, `Gives`, `Entry`) followed by `: ` is a problem: state the fact in the summary and leave out the reason.
- Area files hold **sections** as `## <name>`; `system.md` holds none. A section is a one-sentence **summary** paragraph, then its body:
  - An **entry point**'s summary starts with `When ` and names the event from outside that starts it. Its body is numbered steps: its flow.
  - An **operation**'s summary is any other sentence and says what it does to which data, including any fact that matters, such as a guarantee or a departure from the usual practice. If it coordinates other operations, its body is numbered steps, and they link at least one operation. If it does one thing, it has no body.
- Data files hold **data** sections as `## <name>`: a one-sentence summary saying what the data is, the way an expert describes it to a colleague, then optionally its **parts**, a bulleted list (`- `) where each item is exactly one link to `data/<slug>` and nothing else. A piece of data lists a part only if some entry point or operation links to that part. A piece of data may be a part of several others.
- **Steps** are a numbered list. Nested lists, indented under a step, are its block.
  - A step with a block is **control**: its text says, in the domain's own words, what governs the steps of its block, such as a condition, a repetition, an event, a time, a failure, a guarantee, or steps that happen together. Any words work. It ends with `:`, and a step ending with `:` has a block.
  - Every other step says what is done.
  - Where work can end early, the step where it ends says so.
- **Links** are `[text](<ID>)` to an operation or a piece of data. An entry point is not a link target. A summary or a step may hold any number of links. The text is the sentence's own words; the target is never shown. Links are not allowed in `system.md` or area prose, and may form cycles.
- **Children:**
  - The children of the system are its top-level areas.
  - The children of an area are its sub-areas, then its entry points. Nothing else is listed.
  - Operations and data are reached only through links. Every operation must be reachable from an entry point, and every piece of data must be linked from a reachable entry point or operation (being listed as a part does not count). Every child must be named in its parent's prose, in any letter case, as written in the child's heading.
- **Domain terms** are marked with backticks and never defined. Backticks and links are the only inline markup. A link with a malformed target stays plain text.
- Only `#` and `##` headings exist.
- **What, not how.** A step names operations and data at the domain's level, and never restates arithmetic, variables, loop indices, or language constructs. An operation an expert names in a phrase has no steps. Data is named at the level the step acts on.

`rosetta verify` does not check that a step starts with a verb, that a parent explains a child well, or the what-not-how rule; those are yours to keep.

`rosetta verify` reports these problems for a node file, as `<file>:<line>`:

- `expected "# <name>" first`
- `only one "# " title per file`
- `heading has no name`
- `only "# " and "## " headings are allowed`
- `system.md holds no pages`
- `needs at least one paragraph`
- `steps belong to entry points and operations`
- `parts belong to data; write steps, or move it to data/`
- `data sections cannot have steps`
- `a part must be exactly one link to data/<slug>`
- `section needs a one-sentence summary`
- `a section's summary is one paragraph`
- `prose after steps or parts`
- `first step or part must not be indented`
- `section name has no letters or digits`
- `duplicate section "<ID>"`
- `duplicate data "<ID>"`
- `unclosed backtick`
- `links are allowed only in summaries, steps, and parts`
- `a step with nested items must end with ":"`
- `a step ending with ":" needs nested items`
- `"<label>" was removed in format 5; state the fact in the summary and leave out the reason`

It reports these for the links and structure between sections, as `<file>:<line>`:

- `link target "<target>" is not an operation or data`, at the summary or step
- `link target "<target>" is an entry point, not an operation or data`, at the summary or step
- `operation "<ID>" is not reachable from any entry point`, at the operation's heading
- `data "<ID>" is not linked from any reachable entry point or operation`, at the data's heading
- `entry point "<ID>" has no steps`, at the entry point's heading
- `operation "<ID>" has steps that link no operation`, at the operation's heading
- `area "<ID>" has no sub-areas or entry points`, at line 1 of the area's file
- `the system has no areas; write an area for each part of the system`, at line 1 of `system.md`
- `prose does not name child "<child name>"`, at line 1 of the parent's file
- `this block repeats the block at line <N>; say its condition once`, at the later control step

It also reports these for the layout:

- `missing system.md`
- `name must be lowercase letters, digits, and "-"`
- `sub-areas need a parent file <name>.md`
- `area ID cannot be "data"; data belongs under .rosetta/data/`
- `cannot read: <error>`
- `parts/ is the version 2 layout; rename it to areas/`, at `.rosetta/parts/`
- `swarm.md is for planning only; delete it once every area is mapped`, at `.rosetta/swarm.md:1`
- `expected "# Swarm" first`, in `.rosetta/swarm.md`
- `expected "- <path>" in a swarm section`, in `.rosetta/swarm.md`
- `area "<ID>" has two sections`, in `.rosetta/swarm.md`

## 4. anchors.json

```json
{
  "version": 5,
  "procedures": {
    "firewall/filter-a-packet": {
      "sources": [
        {
          "path": "src/filter.c",
          "start_line": 210,
          "end_line": 268,
          "sha256": "0000000000000000000000000000000000000000000000000000000000000000"
        }
      ]
    }
  }
}
```

- `version` is `5`.
- Every source has `path`, `start_line`, `end_line`, and `sha256`.
- `start_line` and `end_line` are 1-based and inclusive, with `1 <= start_line <= end_line`.
- written by `rosetta anchor`; `sha256` is what `rosetta hash` prints for the same lines: 64 lowercase hex characters.
- A whole-file anchor is not allowed. A source without `start_line` and `end_line` makes the whole `anchors.json` invalid. Anchor the lines that implement the page.
- `path` is relative to the repository root.
- One page may have several sources.
- A page's anchors cover the code that carries it: an entry point's or operation's own work, a piece of data's declaration or the code that reads it. The pages it links to carry their own anchors.
- Every entry point, operation, and piece of data needs an entry, and every entry needs a page in the map.

`rosetta verify` reports these problems for `anchors.json`:

- `missing anchors.json`
- `cannot read: <error>`
- `invalid anchors.json: <parser error>`
- `unsupported anchors.json version <v>; expected 5` (and for version 4: `unsupported anchors.json version 4; expected 5 — remap with the current skill`)
- `<page ID>: start_line must be at least 1`
- `<page ID>: start_line <s> is after end_line <e>`
- `<page ID>: sha256 must be 64 lowercase hex characters`
- `<page ID>: path must be repository-relative`
- `this page anchors lines <a>-<b> of <path>, which "<other ID>" anchors too; map a piece of code with one page`, at the later page's heading

## 5. .rosettaignore

`.rosetta/.rosettaignore` lists what needs no mapping, so that `rosetta status` and `rosetta verify` leave it out of the unmapped directories.

- One glob per line. `#` starts a comment.
- A trailing `/` matches directories only.
- A leading `/` anchors the glob at the repository root.
- `*` and `?` do not cross `/`.
- `!` and `**` are not supported.
- Without the file, the default rules apply: version control, build output, dependencies, lockfiles, tests and fixtures, and static files such as styles, images, and fonts. `rosetta init` writes these rules into `.rosetta/.rosettaignore`, so you can edit them.

`rosetta verify` reports these problems for `.rosettaignore`, as `.rosetta/.rosettaignore:<line>`, and uses the default rules instead:

- `cannot read: <error>`
- `negation patterns are not supported`
- `** patterns are not supported`
- `empty pattern`

## 6. Statuses

Each page has the status of its worst source.

- FRESH: every source's lines hash to the stored `sha256`.
- STALE: a source hashes differently. The code changed, so reread it and update the text, then re-hash.
- BROKEN: a source file is missing or unreadable, a span ends past the end of the file, or the page has no sources.

Other findings:

- An orphan is an anchor with no page in the map.
- An unanchored page is a map page with no anchor.
- An unmapped directory holds code files outside `.rosettaignore` and has no anchored file at all. Both `rosetta status` and `rosetta verify` report it, and `rosetta verify` fails on it. Files inside a directory that has an anchor, and files in the repository root, are not reported. Coverage beyond that is your judgment.

`rosetta verify` exits 0 when every page is FRESH and there are no problems, orphans, unanchored pages, or unmapped directories. It exits 1 otherwise, and 2 when `.rosetta/` cannot be loaded. `rosetta verify --area <ID>` checks one area in the same way, with the same exit codes.

## 7. rosetta status --json

```json
{
  "version": 5,
  "summary": { "fresh": 1, "stale": 1, "broken": 0 },
  "procedures": [
    {
      "id": "firewall/filter-a-packet",
      "kind": "entry",
      "status": "STALE",
      "sources": [
        {
          "path": "src/filter.c",
          "start_line": 210,
          "end_line": 268,
          "status": "STALE",
          "expected_sha256": "<hex>",
          "actual_sha256": "<hex>"
        }
      ]
    }
  ],
  "orphans": ["firewall/old-step"],
  "unanchored": ["data/connection"],
  "problems": [{ "file": ".rosetta/areas/firewall.md", "line": 12, "message": "<text>" }],
  "unmapped": ["docs/"]
}
```

- `kind` is `entry`, `operation`, or `data`.
- A page's `status` is the worst of its own sources' statuses.
- `actual_sha256` is present only for a STALE source. A BROKEN source carries `reason` (`file_missing`, `unreadable`, or `span_out_of_range`) and `detail`.
- `procedures` are in ID order. `orphans`, `unanchored`, and `unmapped` are sorted. `problems` are ordered by file, then line. `unmapped` entries are repository-relative directories ending in `/` that hold code files outside `.rosettaignore` and no anchored source.
