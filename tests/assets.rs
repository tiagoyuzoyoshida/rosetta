use rosetta::anchor::parse_anchors;
use rosetta::map::Kind;
use std::fmt::Debug;

const FORMAT_MD: &str = include_str!("../assets/FORMAT.md");

fn first_block<'a>(text: &'a str, language: &str) -> &'a str {
    let fence = format!("```{language}\n");
    let start = text.find(&fence).expect("fenced block present") + fence.len();
    let length = text[start..].find("```").expect("block is closed");
    &text[start..start + length]
}

fn no_problems<P: Debug>(problems: &[P]) {
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn format_node_example_reads_cleanly() {
    let block = first_block(FORMAT_MD, "markdown");
    let (area, problems) =
        rosetta::map::read::read_area(".rosetta/areas/firewall.md", "firewall", block);
    no_problems(&problems);
    let area = area.unwrap();
    let ids: Vec<&str> = area.procedures.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["firewall/filter-a-packet"]);
    assert_eq!(area.procedures[0].kind, Kind::Entry);
}

#[test]
fn format_anchors_example_parses_cleanly() {
    let (anchors, problems) = parse_anchors(first_block(FORMAT_MD, "json"));
    no_problems(&problems);
    assert_eq!(anchors.procedures.len(), 1);
}

#[test]
fn format_states_the_rules() {
    for phrase in [
        "When ",
        "A step with a block is **control**",
        "areas/",
        "data/",
        "anchors.json",
        "start_line",
        ".rosettaignore",
        "FRESH",
        "STALE",
        "BROKEN",
        "orphan",
        "unanchored",
        "\"version\": 5",
        "\"kind\": \"entry\"",
        "`operation`",
        "`data`",
    ] {
        assert!(FORMAT_MD.contains(phrase), "FORMAT.md lacks {phrase:?}");
    }
}

#[test]
fn format_lists_anchor_problems() {
    for phrase in [
        "unsupported anchors.json version",
        "sha256 must be 64 lowercase hex characters",
        "path must be repository-relative",
        "invalid anchors.json",
        "this page anchors lines <a>-<b> of <path>, which \"<other ID>\" anchors too; map a piece of code with one page",
    ] {
        assert!(FORMAT_MD.contains(phrase), "FORMAT.md lacks {phrase:?}");
    }
}

#[test]
fn format_lists_every_map_problem() {
    for phrase in [
        "\"<label>\" was removed in format 5; state the fact in the summary and leave out the reason",
        "steps belong to entry points and operations",
        "parts belong to data; write steps, or move it to data/",
        "data sections cannot have steps",
        "a part must be exactly one link to data/<slug>",
        "section needs a one-sentence summary",
        "a section's summary is one paragraph",
        "prose after steps or parts",
        "first step or part must not be indented",
        "links are allowed only in summaries, steps, and parts",
        "section name has no letters or digits",
        "duplicate section \"<ID>\"",
        "duplicate data \"<ID>\"",
        "a step with nested items must end with \":\"",
        "a step ending with \":\" needs nested items",
        "link target \"<target>\" is not an operation or data",
        "link target \"<target>\" is an entry point, not an operation or data",
        "operation \"<ID>\" is not reachable from any entry point",
        "data \"<ID>\" is not linked from any reachable entry point or operation",
        "entry point \"<ID>\" has no steps",
        "operation \"<ID>\" has steps that link no operation",
        "area \"<ID>\" has no sub-areas or entry points",
        "prose does not name child \"<child name>\"",
        "area ID cannot be \"data\"; data belongs under .rosetta/data/",
        "parts/ is the version 2 layout; rename it to areas/",
        "this block repeats the block at line <N>; say its condition once",
        "swarm.md is for planning only; delete it once every area is mapped",
        "expected \"# Swarm\" first",
        "expected \"- <path>\" in a swarm section",
        "area \"<ID>\" has two sections",
        "unsupported anchors.json version <v>; expected 5",
    ] {
        assert!(FORMAT_MD.contains(phrase), "FORMAT.md lacks {phrase:?}");
    }
}

#[test]
fn format_has_no_ml_example() {
    for ml_term in ["trainer", "cross-entropy", "forward pass", "optimizer"] {
        assert!(
            !FORMAT_MD.to_lowercase().contains(ml_term),
            "FORMAT.md still mentions ML term {ml_term:?}"
        );
    }
}

#[test]
fn format_states_unchecked_rules_and_order() {
    for phrase in ["does not check", "sections by their order in the file"] {
        assert!(FORMAT_MD.contains(phrase), "FORMAT.md lacks {phrase:?}");
    }
}

#[test]
fn format_has_no_assets_directory_claim() {
    assert!(!FORMAT_MD.contains("lockfiles, tests, and assets"));
}

const SKILL_MD: &str = include_str!("../assets/SKILL.md");

#[test]
fn skill_names_every_agent_command() {
    assert!(!SKILL_MD.starts_with("---"));
    assert!(SKILL_MD.starts_with("# rosetta\n"));
    for command in [
        "rosetta init",
        "rosetta anchor",
        "rosetta status --json",
        "rosetta verify",
        "rosetta find",
        "rosetta show",
    ] {
        assert!(SKILL_MD.contains(command), "SKILL.md lacks {command:?}");
    }
}

#[test]
fn skill_explains_anchoring() {
    for phrase in [
        "grep -n",
        "STALE",
        "Keep every sentence whose meaning did not change word for word",
        ".rosettaignore",
        "anchors.json",
        "rosetta anchor <page ID> <file>:<start>:<end>",
        "Never edit `.rosetta/anchors.json` by hand",
        "as soon as you write it",
        "write `corrections.md` in that folder",
        "Correct the way a teacher corrects a page",
    ] {
        assert!(SKILL_MD.contains(phrase), "SKILL.md lacks {phrase:?}");
    }
}

#[test]
fn skill_teaches_format5_structure_and_rules() {
    for phrase in [
        "## 1. What the map is",
        "## 2. Mapping a repository",
        "Plan the whole map before any page gets steps",
        "Run `rosetta swarm` and fix every problem it lists",
        "Delete `.rosetta/swarm.md`",
        "## 3. Mapping one area",
        "rosetta verify --area <your area ID>",
        "## 4. Rules",
        "## 5. Anchoring",
        "## 6. Updating after code changes",
        "## 7. Updating the map for a review",
        "## 8. Answering a person's questions with the map",
        "## 9. Complete examples",
        "When ",
        "Control is a phrase over a block, in the domain's own words",
        "Name control at the level an expert names it",
        "Until the server answers, retrying with exponential backoff:",
        "All at once, or not at all:",
        "Until a pass changes nothing (a fixed point):",
        "If either bumper is pressed:",
        "What, not why or how",
        "Stop where a domain name says it all",
        "Name data at the level the step acts on",
        "Never teach domain terms",
        "Entry points start with `When`",
        "Every page exists once",
        "Area and system prose names every child",
    ] {
        assert!(SKILL_MD.contains(phrase), "SKILL.md lacks {phrase:?}");
    }
}

#[test]
fn skill_has_three_domain_examples() {
    for phrase in ["packet", "ROS bag", "frontmatter", "rosetta verify"] {
        assert!(SKILL_MD.contains(phrase), "SKILL.md lacks {phrase:?}");
    }
}

#[test]
fn skill_has_no_ml_example() {
    let lower = SKILL_MD.to_lowercase();
    for ml_term in ["train", "neural", "gradient", "loss"] {
        assert!(
            !lower.contains(ml_term),
            "SKILL.md mentions ML term {ml_term:?}"
        );
    }
    assert!(
        lower.matches("model").count() <= 1,
        "SKILL.md mentions 'model' outside the generic rule"
    );
}

#[test]
fn skill_teaches_no_labels() {
    for label in [
        "Gives:",
        "Effects:",
        "Owns:",
        "Must hold:",
        "Always:",
        "Why:",
        "Flow:",
    ] {
        assert!(
            SKILL_MD.matches(label).count() <= 1,
            "SKILL.md mentions {label:?} outside the negative rule"
        );
    }
    assert!(
        SKILL_MD.matches("Takes:").count() <= 2,
        "SKILL.md mentions Takes: outside the negative rule and before example"
    );
}

#[test]
fn skill_mentions_no_old_format() {
    for text in [SKILL_MD, FORMAT_MD] {
        for old in [
            "topology.rosetta",
            "ir_file",
            ".rosetta/modules",
            "spec.ebnf",
        ] {
            assert!(!text.contains(old), "found {old:?}");
        }
    }
    assert!(!FORMAT_MD.contains("\"version\": 3"));
}

#[test]
fn format_and_skill_define_system_name_rule() {
    for (name, text) in [("FORMAT.md", FORMAT_MD), ("SKILL.md", SKILL_MD)] {
        for phrase in [
            "project's own name",
            "README",
            "manifest",
            "folder name",
            "never a description of it",
        ] {
            assert!(text.contains(phrase), "{name} lacks {phrase:?}");
        }
    }
}

const README_MD: &str = include_str!("../README.md");

#[test]
fn readme_mentions_every_user_command() {
    for command in ["rosetta init", "rosetta update"] {
        assert!(README_MD.contains(command), "README.md lacks {command:?}");
    }
}

#[test]
fn readme_mentions_no_old_format() {
    for old in [
        "topology",
        ".rosetta/modules",
        "spec.ebnf",
        "ir_file",
        "Takes:",
        "Gives:",
        "Entry:",
        "Fails when:",
        "Owns:",
        "Must hold:",
        "Effects:",
    ] {
        assert!(!README_MD.contains(old), "found {old:?}");
    }
}

#[test]
fn readme_presents_navigation_and_understanding() {
    assert!(README_MD.contains("Navigate and understand any codebase in natural language."));
    assert!(!README_MD.contains("tells you when the description falls out of date"));
}
