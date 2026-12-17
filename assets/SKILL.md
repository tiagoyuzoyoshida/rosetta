# rosetta

## 1. What the map is

> **Rosetta shows what a system does, in the words of its domain: where it starts, what data it holds, what it does with that data, and in what order. It never teaches the domain, never says why, never restates code. It is the shared map between a person and their agent.**

- **Entry points** (`When …`): where control enters from outside; a one-sentence summary and numbered steps.
- **Operations**: what is done to data; a coordinating operation has numbered steps, and a single-thing operation has only a summary.
- **Data** (`data/<group>.md`): what the system holds and passes along; a one-sentence summary and optional `- [Part](data/<slug>)` parts.
- **Control**: how steps relate (a condition, a repetition, an event, a time, a failure, a guarantee, steps that happen together), written in your own words as a step ending in `:` with the steps it governs indented under it; it has no pages of its own.
- **Layout**: `.rosetta/system.md` at the root, `.rosetta/areas/<area>.md` (and `<area>/<sub>.md`) for areas, entry points, and operations, `.rosetta/data/<group>.md` for data, `anchors.json`, and `.rosettaignore`.

## 2. Mapping a repository

You are the lead. Plan the whole map before any page gets steps, the way a unit surveys new ground before it moves: see the whole, understand it, then write. Do the five phases in order; each ends with a check.

1. **Survey.** Run `rosetta init` if `.rosetta/` does not exist. Add every directory that is not the product (tests, docs, examples, generated or vendored code) to `.rosetta/.rosettaignore`, then run `rosetta survey`. Its last line sizes the work: map it yourself, or with a number of workers, and whether to send scouts.
2. **Understand.** Read the README, the manifests, and every entry point of the code: command-line parsers, HTTP/RPC routes, scheduled jobs, event handlers, `main`, and the library's public API. Open whatever else you need until you can name the system's parts, the data that passes between them, and the operations more than one part uses. If the survey says to send scouts, launch one read-only subagent per directory it lists, all at once, each with: `Read the code under <directory> without writing anything, and report: each entry point (file, line, and the outside event that starts it), the data it passes to code outside <directory>, and the operations that code outside <directory> calls.` Read their reports instead of that code.
3. **Plan, as the skeleton of the map.** Write, in this order:
   1. `.rosetta/system.md`: use the project's own name as the title — the one its README uses, else the one in its manifest, else the repository's folder name, never a description of it; in the first sentence, what kind of system this is in its domain's standard terms; then the domain's standard parts, any departures from that shape, and every top-level area.
   2. One area file per part under `.rosetta/areas/` (ordered with numeric prefixes like `01-` in domain order, sub-areas when an area has more than about seven children), with its prose and every entry point as `## <Name>` with its `When …` summary and no steps yet.
   3. Every operation and piece of data that more than one area will use, written once, in full, in the area or data file that owns it.
   4. The anchors of every page you wrote, with `rosetta anchor`.
   5. `.rosetta/swarm.md`: `# Swarm`, then one section `## <area ID>` per area that holds entry points, listing as `- <path>` the files and directories (ending in `/`) whose code that area's worker maps. Every code file falls under exactly one section.

   Run `rosetta swarm` and fix every problem it lists until it prints one prompt per area.
4. **Workers.** If you can launch subagents, launch one per prompt that `rosetta swarm` printed, all at once, each given that prompt alone, and wait for all of them. Otherwise, follow section 3 for each area yourself, one after another. When the survey said to map it yourself, follow section 3 for each area yourself.
5. **Consolidate.** Run `rosetta verify` and fix every problem: merge two pages that anchor the same lines into one and link it from both places, fix links between areas, and make every page reachable. Then read the map from `system.md` down, page by page, against section 4: one voice, one level of detail, and every control phrase said as an expert in the domain says it. Delete `.rosetta/swarm.md` and run `rosetta verify` until it exits 0. Stop only then.

## 3. Mapping one area

You map one area of a map whose plan is already written. Your prompt names the area; its section in `.rosetta/swarm.md` lists the code you map.

1. Read `.rosetta/system.md`, your area's file, and every file under `.rosetta/data/`, so you know the plan and the pages already written.
2. Read all the code under your paths. For each of your entry points, trace its flow from start to end and decide its steps, the operations they call, and the data each acts on, before you write anything.
3. Write each entry point's steps, then the operations and data they need: operations in your area's file, data in `.rosetta/data/<your area ID with / replaced by ->.md`. Link the plan's pages and other areas' pages; never write a page that already exists, and edit no other file.
4. Anchor each page as soon as you write it, with `rosetta anchor`.
5. Run `rosetta verify --area <your area ID>` and fix everything it lists. Links to pages another worker has not written yet do not fail it. Finish when it exits 0.

## 4. Rules

- **What, not why or how**: state what happens in domain terms; never write reasons, arithmetic, variable names, field names, or language constructs.
  - Before: `1. Loop i from 0 to hdr.len, summing u16 words into acc and folding carries.`
  - After: `1. Verify the [packet](data/packet)'s TCP checksum.`
- **Stop where a domain name says it all**: an operation an expert names in a phrase gets one or two sentences and no steps.
  - Before: `## Plan A* path` followed by 5 steps of open-set priority queue, heuristic scoring, and backtracking.
  - After: `## Plan A* path` / `Finds the shortest obstacle-free path on the occupancy grid from the robot's pose to the target ball.`
- **Name data at the level the step acts on**: name the whole or the part that the step actually reads or writes.
  - Before: `1. Extract the ROS bag and filter the ROS bag's IMU readings.`
  - After: `1. Extract the [ROS bag](data/ros-bag).` then `2. Filter the [IMU readings](data/imu-readings).`
- **A model or complex structure is characterized in one sentence, never opened**: describe what it is without listing internal layers, fields, or weights.
  - Before: `## Occupancy grid` / `A 2D array of float32 cells with width, height, origin_x, origin_y, and resolution.`
  - After: `## Occupancy grid` / `A 2D grid of cell probabilities representing free space and obstacles around the robot.`
- **Parts only when some page links them**: a data page lists `- [Part](data/<slug>)` only when an entry point or operation links to that part.
  - Before: `## Packet` listing `- [IP header](data/ip-header)` when no step links `data/ip-header`.
  - After: `## Packet` with only its one-sentence summary and no parts list.
- **Facts in summaries, never labels**: put guarantees or failure behavior in the summary; never write `Always:`, `Why:`, `Flow:`, `Takes:`, `Gives:`, `Effects:`, `Owns:`, `Must hold:`, `Fails when:`, or `Entry:`.
  - Before: `Takes: a rules file.\nFails when: it does not parse; keeps old rules.`
  - After: `When an operator runs \`fw reload\`, the new rules file replaces the active rule set without dropping tracked connections, or keeps the old rules if parsing fails.`
- **Control is a phrase over a block, in the domain's own words**: whenever something governs other steps (a condition, a repetition, an event, a deadline, a failure, a guarantee, steps that happen together), write it as one step ending in `:` and indent the steps it governs under it, even when it governs only one. Say it the way an expert in the domain would; any words work, not only `If` or `For each`. Never hide control inside a sentence. Every other step starts with what is done.
  - Before: `1. Walk the rules in order, applying the first match and dropping if none matches.`
  - After: `1. For each rule, in order:` / `   1. If it matches the packet:` / `      1. Apply its verdict and stop.` / `2. Drop the packet.`
  - Before: `1. Swap in the new rules file unless it fails to parse, so traffic never sees half a rule set.`
  - After: `1. All at once, or not at all:` / `   1. Parse the new rules file.` / `   2. Replace the active rule set.`
  - Before: `1. Render each page, retrying once on failure and reporting the error if it fails again.`
  - After: `1. For each page:` / `   1. Render it.` / `   2. If rendering fails twice:` / `      1. Report the template error.`
  - Phrases experts use: `Whenever a packet arrives on the WAN interface:`, `Until every ball is picked up:`, `If the camera has sent no frame for a second:`, `At the same time:`, `Every night:`, `If that fails:`, `Otherwise:`.
- **Name control at the level an expert names it**: when a known pattern governs the steps, name the pattern in one control phrase instead of spelling out the conditions, counters, and thresholds that implement it. Say each condition once, even when the code checks it in several places. Nested `If` and `Otherwise` steps over flags and counts are the code's shape, not the domain's. Two control steps with the same block are a problem in `rosetta verify`: say the condition once.
  - Before: `1. Send the request.` / `2. If no reply came within the timeout:` / `   1. Double the timeout.` / `   2. If the attempts are used up:` / `      1. Give up.` / `   3. Otherwise:` / `      1. Send the request again.`
  - After: `1. Until the server answers, retrying with exponential backoff:` / `   1. Send the request.`
  - Before: `2. If the bumper is pressed:` / `   1. Stop the motors.` and, three steps later, the same block again.
  - After: `1. Whenever the bumper is pressed:` / `   1. Stop the motors and back away.`, said once.
  - Before: `1. For each page:` / `   1. If its source is unchanged since the last build:` / `      1. If its template is unchanged too:` / `         1. Skip it.`
  - After: `1. For each page changed since the last build (an incremental build):` / `   1. Render it.`
  - Before: `1. For each pass:` / `   1. Run the optimizations.` / `   2. If no pass changed anything:` / `      1. Stop.`
  - After: `1. Until a pass changes nothing (a fixed point):` / `   1. Run the optimizations.`
  - Before: `1. If the left bumper is pressed:` / `   1. Stop the motors and back away.` / `2. If the right bumper is pressed:` / `   1. Stop the motors and back away.`
  - After: `1. If either bumper is pressed:` / `   1. Stop the motors and back away.`
  - Test: read the control phrase aloud to an expert in the field. If they would say it shorter, or by a name, write that.
- **Several links per step are normal**: link every operation and data page a step uses with `[text](<ID>)` using the sentence's own words.
- **Never teach domain terms, mark them with backticks**: wrap domain terms like `` `5-tuple` `` or `` `IMU` `` in backticks and never define them.
  - Before: `Read the \`IMU\`, an inertial measurement unit measuring acceleration and angular rate.`
  - After: `Read the [IMU readings](data/imu-readings).`
- **Entry points start with `When`**: every entry point summary starts with `When ` and names the outside event (the only place a CLI command, route, or symbol name may appear).
- **Every page exists once — link it, never copy it**: define shared operations and data once and link to them from every caller.
- **Area and system prose names every child**: `system.md` names every top-level area, and each area's prose names every sub-area and entry point in connected sentences.
- **Prose describes the domain, never the map**: system and area prose says what the system or area does in the domain's terms and names each child; it never mentions where operations live, which pages are shared or reused, or that a standard part has no area. When the domain's standard parts include parts that hold no entry point (for example data or configuration), the system prose may name them as part of the system, without commenting on the map.
  - Before: `Rules holds Match the rules, which the other areas reuse.`
  - After: `Rules holds the operator's policy, starting with Reload the rules.`

## 5. Anchoring

- **Entry points and operations**: anchor the lines that carry the page's own work, not the lines of operations it links to.
- **Data**: anchor the type or struct declaration, or the code that reads or builds it.
- Find line numbers with `grep -n` or your editor, then run `rosetta anchor <page ID> <file>:<start>:<end>` (1-based inclusive lines; repository-relative path; whole-file anchors are forbidden; pass `--remove` to delete a page's anchors). Never edit `.rosetta/anchors.json` by hand.

## 6. Updating after code changes

1. Run `rosetta status --json` to find `STALE` or `BROKEN` pages, `orphans`, `unanchored` pages, and `unmapped` directories.
2. For each `STALE` or `BROKEN` page, reread its source lines, update the text if behavior changed, adjust line spans, and re-anchor with `rosetta anchor`. Keep every sentence whose meaning did not change word for word, and change only the words that say something new: a person reviewing the change reads your edits as corrections (a review in rosetta), so a sentence reworded without a new meaning reads as a change that did not happen.
3. Remove orphan anchors, add and anchor any new entry points, operations, or data, and fix broken links or unreachable pages.
4. Run `rosetta verify` until it exits 0.

## 7. Updating the map for a review

1. Update the map in the folder you were given, following section 6. Keep every sentence whose meaning did not change word for word.
2. When `rosetta verify` passes there, write `corrections.md` in that folder. For each page whose summary, steps, or parts you changed, write a heading `## <page ID>`, then the page's summary and its steps (or parts) as they read now, numbered and indented as on the page, with every removed piece of the old text kept in place inside `[-…-]` and every new piece inside `{+…+}`. Write a whole removed step as one line inside `[-…-]`.
3. Correct the way a teacher corrects a page: mark whole phrases, put each replacement right after what it replaces, and leave unmarked what did not change in meaning or only in punctuation. Rosetta checks that removing the new pieces gives the old text and removing the old pieces gives the new text, word for word, and ignores a page that fails.
4. If you were told where the change's author wrote their own map, compare each page you changed, added, or removed with the same page there, and write `check.md` in the folder: one line `- <page ID>: <what differs, in one sentence>` for each page whose meaning differs, or the single line `No differences.`

## 8. Answering a person's questions with the map

1. Run `rosetta find <query> [--json]` to list pages whose name or summary matches `<query>`.
2. Run `rosetta show <ID> [--json]` to inspect the page's summary, steps or parts, links, where it appears, and anchored source ranges.
3. Read those source ranges in the repository, then answer the question while naming the map page to open.

Worked exchange:

- Person: "How does packet connection tracking expire idle flows?"
- Agent runs `rosetta find connection`, sees `01-packet-filtering/look-up-the-connection` (`Packet filtering › Filter a packet › Inspect the flow › Look up the connection`), then runs `rosetta show 01-packet-filtering/look-up-the-connection`.
- Agent reads the anchored range listed under `Sources:` (`src/conntrack.c:42-88`) to verify the timeout detail, then answers: "Idle flows are evicted on lookup once `last_seen` exceeds the protocol timeout. Open **Look up the connection** in `rosetta` (`Packet filtering › Filter a packet › Inspect the flow › Look up the connection`)."

## 9. Complete examples

### Network security (stateful firewall)

```markdown
<!-- .rosetta/system.md -->
# Firewall

A stateful packet filter in the standard split: Packet filtering and Connection tracking; departs by evaluating rules first-match-wins instead of most-specific-first.
```

```markdown
<!-- .rosetta/areas/01-packet-filtering.md -->
# Packet filtering

Decides packet by packet whether traffic crosses the network boundary; start with Filter a packet.

## Filter a packet

When a [packet](data/packet) arrives on any interface, the firewall lets it pass or drops it.

1. If the [packet](data/packet) is malformed:
   1. Drop it and stop.
2. [Inspect the flow](01-packet-filtering/inspect-the-flow) against the [connection table](data/connection-table).
3. If the verdict is accept:
   1. Let the [packet](data/packet) pass.
4. Otherwise:
   1. Drop the [packet](data/packet).

## Inspect the flow

Checks an existing [connection](data/connection) or evaluates policy rules to produce a verdict.

1. [Look up the connection](01-packet-filtering/look-up-the-connection) in the [connection table](data/connection-table).
2. If it is found and established:
   1. Return accept and stop.
3. For each rule, in order:
   1. If it matches the [packet](data/packet):
      1. Return its verdict and stop.
4. Return drop.

## Look up the connection

Finds the [packet](data/packet)'s [connection](data/connection) in the [connection table](data/connection-table) by its `5-tuple`, expiring flows idle past their timeout.
```

```markdown
<!-- .rosetta/data/network.md -->
# Network data

## Packet

An IP packet with its `5-tuple`, as read from the network interface.

## Connection table

The flows the firewall has already allowed, keyed by `5-tuple`.

- [Connection](data/connection)

## Connection

One allowed flow with its `5-tuple`, `TCP state`, and last-seen timestamp.
```

### Robotics (ball-collecting robot)

```markdown
<!-- .rosetta/system.md -->
# Ball collector

An autonomous ball-collecting robot in three parts: Perception, Planning, and Actuation; departs by replaying recorded sensor logs offline through the same pipeline.
```

```markdown
<!-- .rosetta/areas/01-perception.md -->
# Perception

Turns raw sensor streams into a field state; start with Replay recording for offline runs.

## Replay recording

When an operator runs `robot replay <bag>`, the robot processes a [ROS bag](data/ros-bag) and emits ball detections.

1. [Unpack sensor frames](01-perception/unpack-sensor-frames) from the [ROS bag](data/ros-bag).
2. For each frame:
   1. [Estimate pose](01-perception/estimate-pose) from the [IMU readings](data/imu-readings).
   2. If a ball is visible:
      1. Record its field position.

## Unpack sensor frames

Extracts time-aligned camera frames and [IMU readings](data/imu-readings) from a [ROS bag](data/ros-bag).

1. Read the index of the [ROS bag](data/ros-bag).
2. [Synchronize streams](01-perception/synchronize-streams) by timestamp.

## Synchronize streams

Pairs each camera frame with the nearest [IMU readings](data/imu-readings) within the frame window.

## Estimate pose

Integrates linear acceleration and angular velocity from the [IMU readings](data/imu-readings) to update the robot's `6-DOF` pose.
```

```markdown
<!-- .rosetta/data/sensors.md -->
# Sensor data

## ROS bag

A recorded mission log containing timestamped camera and inertial topics.

- [IMU readings](data/imu-readings)

## IMU readings

Raw three-axis accelerometer and gyroscope samples from the robot's `IMU`.
```

### Static-site generator

```markdown
<!-- .rosetta/system.md -->
# Site builder

A static-site generator in two stages: Content loading and Site rendering; departs by bundling per-component styles instead of a single global stylesheet.
```

```markdown
<!-- .rosetta/areas/02-site-rendering.md -->
# Site rendering

Transforms parsed content into HTML and assets; start with Build site.

## Build site

When the author runs `site build`, every [page](data/page) is rendered through its [layout template](data/layout-template) into the output directory.

1. For each [page](data/page) in the [site tree](data/site-tree):
   1. [Render page](02-site-rendering/render-page) using its [layout template](data/layout-template).
   2. If rendering fails:
      1. Report the template error and stop.
   3. Write the HTML output to disk.

## Render page

Combines a [page](data/page) with its [layout template](data/layout-template) and scoped styles into HTML.

1. [Resolve template](02-site-rendering/resolve-template) for the [page](data/page).
2. Expand template variables and inline component styles.

## Resolve template

Selects the [layout template](data/layout-template) named in the [page](data/page)'s `frontmatter`, falling back to the section default.
```

```markdown
<!-- .rosetta/data/site.md -->
# Site data

## Site tree

The hierarchy of content documents and section indexes discovered under the source directory.

- [Page](data/page)

## Page

One content document with its parsed `frontmatter`, Markdown body, and output URL path.

## Layout template

A named HTML template with slots for page content and component styles.
```
