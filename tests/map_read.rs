use rosetta::map::model::slug;
use rosetta::map::read::{read_area, read_data, read_system};
use rosetta::map::{inline, Area, Inline, Kind, Problem, Procedure, Step};

const FILE: &str = ".rosetta/areas/firewall.md";
const ID: &str = "firewall";

const EXAMPLE: &str = "# Firewall

The firewall decides whether traffic crosses the network boundary.
You will find Filter a packet here.

## Filter a packet

When a [packet](data/packet) arrives on any interface, the firewall lets it pass or drops it.

1. Stop if the packet is malformed, and drop it.
2. If the connection is established, let the packet pass.
3. Otherwise:
   1. Check the rules.
4. Count the packet under its `verdict`.
";

fn area(source: &str) -> (Option<Area>, Vec<Problem>) {
    read_area(FILE, ID, source)
}

fn problem(line: usize, message: &str) -> Problem {
    Problem {
        file: FILE.to_string(),
        line,
        message: message.to_string(),
    }
}

fn step(text: &str, line: usize, steps: Vec<Step>) -> Step {
    Step {
        text: text.to_string(),
        line,
        links: Vec::new(),
        steps,
    }
}

/// An area with a valid body (lines 1 to 4), followed by `rest` from line 5.
fn with_body(rest: &str) -> String {
    format!("# T\n\nBody.\n\n{rest}")
}

/// An area with one procedure heading at line 5 and `rest` from line 7.
fn with_procedure(rest: &str) -> String {
    with_body(&format!("## Op\n\n{rest}"))
}

fn assert_only_problem(source: &str, expected: Problem) {
    let (node, problems) = area(source);
    assert!(node.is_some(), "node must still be returned");
    assert_eq!(problems, vec![expected]);
}

#[test]
fn example_area_reads_exactly() {
    let expected = Area {
        id: ID.to_string(),
        name: "Firewall".to_string(),
        file: FILE.to_string(),
        paragraphs: vec![
            "The firewall decides whether traffic crosses the network boundary. \
             You will find Filter a packet here."
                .to_string(),
        ],
        procedures: vec![Procedure {
            id: "firewall/filter-a-packet".to_string(),
            name: "Filter a packet".to_string(),
            file: FILE.to_string(),
            line: 6,
            summary:
                "When a [packet](data/packet) arrives on any interface, the firewall lets it pass or drops it."
                    .to_string(),
            kind: Kind::Entry,
            steps: vec![
                step("Stop if the packet is malformed, and drop it.", 10, vec![]),
                step(
                    "If the connection is established, let the packet pass.",
                    11,
                    vec![],
                ),
                step(
                    "Otherwise:",
                    12,
                    vec![step("Check the rules.", 13, vec![])],
                ),
                step("Count the packet under its `verdict`.", 14, vec![]),
            ],
        }],
        areas: vec![],
    };
    assert_eq!(area(EXAMPLE), (Some(expected), vec![]));
}

#[test]
fn text_before_title_is_a_problem() {
    assert_only_problem(
        "stray\n# T\n\nBody.\n",
        problem(1, "expected \"# <name>\" first"),
    );
}

#[test]
fn file_without_title_yields_no_node() {
    let (node, problems) = area("stray\nmore\n");
    assert_eq!(node, None);
    assert_eq!(problems, vec![problem(1, "expected \"# <name>\" first")]);
}

#[test]
fn empty_file_is_a_problem() {
    for source in ["", "\n  \n"] {
        let (node, problems) = area(source);
        assert_eq!(node, None);
        assert_eq!(problems, vec![problem(0, "expected \"# <name>\" first")]);

        let (system, problems) = read_system(FILE, source);
        assert_eq!(system, None);
        assert_eq!(problems, vec![problem(0, "expected \"# <name>\" first")]);
    }
}

#[test]
fn second_title_is_a_problem() {
    assert_only_problem(
        &with_body("# U\n"),
        problem(5, "only one \"# \" title per file"),
    );
}

#[test]
fn empty_title_is_a_problem() {
    assert_only_problem("# \n\nBody.\n", problem(1, "heading has no name"));
}

#[test]
fn empty_procedure_name_is_a_problem() {
    let (node, problems) = area(&with_body("## \n\nSummary.\n\n1. Do it.\n"));
    assert!(node.is_some());
    assert_eq!(problems, vec![problem(5, "heading has no name")]);
}

#[test]
fn deep_heading_is_a_problem() {
    assert_only_problem(
        &with_body("### Deep\n"),
        problem(5, "only \"# \" and \"## \" headings are allowed"),
    );
}

#[test]
fn bare_hash_is_a_deep_heading() {
    assert_only_problem(
        &with_body("#tag\n"),
        problem(5, "only \"# \" and \"## \" headings are allowed"),
    );
}

#[test]
fn system_holds_no_procedures() {
    let (system, problems) = read_system(
        "s.md",
        "# S\n\nBody.\n\n## Op\n\nSkipped.\n\n1. Skipped.\n\n## Op two\n",
    );
    assert_eq!(system.map(|system| system.name), Some("S".to_string()));
    let lines_and_messages: Vec<(usize, &str)> = problems
        .iter()
        .map(|problem| (problem.line, problem.message.as_str()))
        .collect();
    assert_eq!(
        lines_and_messages,
        vec![
            (5, "system.md holds no pages"),
            (11, "system.md holds no pages"),
        ]
    );
}

#[test]
fn area_without_paragraph_is_a_problem() {
    assert_only_problem(
        "# T\n\n## Op\n\nSum.\n",
        problem(1, "needs at least one paragraph"),
    );
}

#[test]
fn system_without_paragraph_is_a_problem() {
    let (system, problems) = read_system("s.md", "# S\n");
    assert!(system.is_some());
    assert_eq!(
        problems,
        vec![Problem {
            file: "s.md".to_string(),
            line: 1,
            message: "needs at least one paragraph".to_string(),
        }]
    );
}

#[test]
fn step_in_node_text_is_a_problem() {
    assert_only_problem(
        &with_body("1. Do it.\n"),
        problem(5, "steps belong to entry points and operations"),
    );
}

#[test]
fn part_in_node_text_is_a_problem() {
    assert_only_problem(
        &with_body("- a field\n"),
        problem(5, "parts belong to data; write steps, or move it to data/"),
    );
    let (_, sys_problems) = read_system(FILE, "# S\n\nBody.\n\n- a field\n");
    assert_eq!(
        sys_problems,
        vec![problem(
            5,
            "parts belong to data; write steps, or move it to data/"
        )]
    );
}

#[test]
fn labeled_lines_are_problems() {
    let labels = [
        "Always",
        "Why",
        "Flow",
        "Owns",
        "Must hold",
        "Fails when",
        "Effects",
        "Takes",
        "Gives",
        "Entry",
    ];
    for label in labels {
        let expected = format!(
            "\"{label}\" was removed in format 5; state the fact in the summary and leave out the reason"
        );
        let (_, area_problems) = area(&with_body(&format!("{label}: x.\n")));
        assert_eq!(area_problems, vec![problem(5, &expected)]);

        let (_, proc_problems) = area(&with_procedure(&format!("Sum.\n\n1. Go.\n\n{label}: x.\n")));
        assert_eq!(proc_problems, vec![problem(11, &expected)]);

        let (_, data_problems) = read_data(
            ".rosetta/data/d.md",
            &format!("# Data\n\n## Thing\n\nA thing.\n\n{label}: x.\n"),
        );
        assert_eq!(
            data_problems,
            vec![Problem {
                file: ".rosetta/data/d.md".to_string(),
                line: 7,
                message: expected,
            }]
        );
    }
}

#[test]
fn procedure_without_summary_is_a_problem() {
    assert_only_problem(
        &with_procedure("1. Do it.\n"),
        problem(5, "section needs a one-sentence summary"),
    );
}

#[test]
fn second_summary_paragraph_is_a_problem() {
    let (node, problems) = area(&with_procedure("One.\n\nTwo.\nStill two.\n\n1. Do it.\n"));
    assert_eq!(
        problems,
        vec![problem(9, "a section's summary is one paragraph")]
    );
    assert_eq!(node.unwrap().procedures[0].summary, "One.");
}

#[test]
fn prose_after_steps_is_a_problem() {
    assert_only_problem(
        &with_procedure("Summary.\n\n1. Do it.\nThen more.\n"),
        problem(10, "prose after steps or parts"),
    );
}

#[test]
fn operation_without_steps_is_valid() {
    let (node, problems) = area(&with_procedure("Summary.\n"));
    assert!(problems.is_empty());
    let op = &node.unwrap().procedures[0];
    assert_eq!(op.kind, Kind::Operation);
    assert!(op.steps.is_empty());
}

#[test]
fn bulleted_body_in_area_section_is_a_problem() {
    assert_only_problem(
        &with_procedure("One request.\n\n- [Field](data/field)\n"),
        problem(9, "parts belong to data; write steps, or move it to data/"),
    );
}

#[test]
fn indented_first_step_is_a_problem() {
    let (node, problems) = area(&with_procedure("Summary.\n\n  1. Do it.\n2. Then.\n"));
    assert_eq!(
        problems,
        vec![problem(9, "first step or part must not be indented")]
    );
    let steps = node.unwrap().procedures.remove(0).steps;
    assert_eq!(
        steps,
        vec![step("Do it.", 9, vec![]), step("Then.", 10, vec![])]
    );
}

#[test]
fn duplicate_procedure_is_a_problem() {
    let source = with_body("## Op\n\nS.\n\n1. A.\n\n## OP!\n\nS.\n\n1. A.\n");
    let (node, problems) = area(&source);
    assert_eq!(
        problems,
        vec![problem(11, "duplicate section \"firewall/op\"")]
    );
    assert_eq!(node.unwrap().procedures.len(), 2);
}

#[test]
fn procedure_name_without_letters_is_a_problem() {
    assert_only_problem(
        &with_body("## ü\n\nS.\n\n1. A.\n"),
        problem(5, "section name has no letters or digits"),
    );
}

#[test]
fn unclosed_backtick_is_a_problem_in_every_kept_text() {
    let source = with_procedure("Sum `x.\n\n1. Do `it.\n");
    let (node, problems) = area(&source);
    assert!(node.is_some());
    assert_eq!(
        problems,
        vec![
            problem(7, "unclosed backtick"),
            problem(9, "unclosed backtick"),
        ]
    );
    assert_only_problem("# T\n\nBody `x.\n", problem(3, "unclosed backtick"));
}

#[test]
fn paragraphs_join_lines_and_split_on_blank() {
    let (node, problems) = area("# T\n\n  one\n two  \n\nthree\n");
    assert_eq!(problems, vec![]);
    assert_eq!(
        node.unwrap().paragraphs,
        vec!["one two".to_string(), "three".to_string()]
    );
}

#[test]
fn step_nesting_follows_indent() {
    let source =
        with_procedure("Summary.\n\n1. a:\n   1. b:\n      1. c\n   2. d\n2. e:\n  1. odd\n");
    let (node, problems) = area(&source);
    assert_eq!(problems, vec![]);
    let steps = node.unwrap().procedures.remove(0).steps;
    assert_eq!(
        steps,
        vec![
            step(
                "a:",
                9,
                vec![
                    step("b:", 10, vec![step("c", 11, vec![])]),
                    step("d", 12, vec![]),
                ]
            ),
            step("e:", 13, vec![step("odd", 14, vec![])]),
        ]
    );
}

#[test]
fn step_with_unmatched_indent_is_a_sibling_at_the_shallower_level() {
    let source = with_procedure("Summary.\n\n1. a:\n    1. b\n  1. c\n");
    let (node, problems) = area(&source);
    assert_eq!(problems, vec![]);
    let steps = node.unwrap().procedures.remove(0).steps;
    assert_eq!(
        steps,
        vec![
            step("a:", 9, vec![step("b", 10, vec![])]),
            step("c", 11, vec![]),
        ]
    );
}

#[test]
fn crlf_lines_read_like_lf() {
    let crlf = EXAMPLE.replace('\n', "\r\n");
    assert_eq!(area(&crlf), area(EXAMPLE));
}

#[test]
fn system_reads_name_and_paragraphs() {
    let (system, problems) = read_system("s.md", "# Shop\n\nSells things.\nTo people.\n");
    assert_eq!(problems, vec![]);
    let system = system.unwrap();
    assert_eq!(system.name, "Shop");
    assert_eq!(
        system.paragraphs,
        vec!["Sells things. To people.".to_string()]
    );
}

#[test]
fn problems_are_sorted_by_line() {
    let (_, problems) = area("# T\n\nAlways: a.\n\n### x\n1. s\nBody\n");
    let lines: Vec<usize> = problems.iter().map(|problem| problem.line).collect();
    let mut sorted = lines.clone();
    sorted.sort();
    assert_eq!(lines, sorted);
    assert!(lines.len() > 1);
}

#[test]
fn malformed_lines_never_panic() {
    let lines = [
        "",
        "#",
        "##",
        "# ",
        "1.",
        "1. ",
        "   7. x",
        "Owns:",
        "Owns: ",
        "`",
        "``",
        "\t1. x",
        "999999999999999999999. x",
        "## ü",
        "# a\n## b\n   1. x",
    ];
    for line in lines {
        let _ = read_area(FILE, ID, line);
        let _ = read_system("s.md", line);
    }
}

#[test]
fn inline_plain_only() {
    assert_eq!(
        inline("just words"),
        vec![Inline::Plain("just words".into())]
    );
    assert_eq!(inline(""), vec![]);
}

#[test]
fn inline_term_in_the_middle() {
    assert_eq!(
        inline("run the `forward pass` now"),
        vec![
            Inline::Plain("run the ".into()),
            Inline::Term("forward pass".into()),
            Inline::Plain(" now".into()),
        ]
    );
}

#[test]
fn inline_adjacent_terms() {
    assert_eq!(
        inline("`a``b`"),
        vec![Inline::Term("a".into()), Inline::Term("b".into())]
    );
}

#[test]
fn inline_unclosed_backtick_stays_plain() {
    assert_eq!(
        inline("see `a` and `b"),
        vec![
            Inline::Plain("see ".into()),
            Inline::Term("a".into()),
            Inline::Plain(" and `b".into()),
        ]
    );
}

#[test]
fn inline_empty_backticks_are_an_empty_term() {
    assert_eq!(
        inline("a``b"),
        vec![
            Inline::Plain("a".into()),
            Inline::Term(String::new()),
            Inline::Plain("b".into()),
        ]
    );
}

#[test]
fn slug_keeps_lowercase_alphanumerics_and_collapses_the_rest() {
    assert_eq!(slug("Train step!"), "train-step");
    assert_eq!(slug("--A  b--"), "a-b");
    assert_eq!(slug("ü"), "");
}

fn only_procedure(source: &str) -> Procedure {
    let (node, problems) = area(source);
    assert_eq!(problems, vec![]);
    node.unwrap().procedures.remove(0)
}

#[test]
fn section_kind_follows_from_summary() {
    let entry = only_procedure(&with_procedure(
        "When a request arrives, handle it.\n\n1. Go.\n",
    ));
    assert_eq!(entry.kind, Kind::Entry);

    let op = only_procedure(&with_procedure("Handles a request.\n\n1. Go.\n"));
    assert_eq!(op.kind, Kind::Operation);
}

#[test]
fn step_links_are_read_in_order() {
    let procedure = only_procedure(&with_procedure(
        "Sum with [a](data/a).\n\n1. [Read it](optimizers/read-gradients) from [b](data/b) and [c](data/c):\n   1. [Nested](a/b)\n",
    ));
    assert_eq!(procedure.summary_links(), vec!["data/a"]);
    assert_eq!(
        procedure.steps[0].links,
        vec!["optimizers/read-gradients", "data/b", "data/c"]
    );
    assert_eq!(procedure.steps[0].steps[0].links, vec!["a/b"]);
}

#[test]
fn malformed_links_stay_text() {
    let procedure = only_procedure(&with_procedure(
        "Sum.\n\n1. Open [a](Bad Target) and [b]() and [](x) and [c](d.\n",
    ));
    assert!(procedure.steps[0].links.is_empty());
    assert_eq!(
        inline("Open [a](Bad Target) and [](x)"),
        vec![Inline::Plain("Open [a](Bad Target) and [](x)".into())]
    );
}

#[test]
fn inline_link_between_text_and_terms() {
    assert_eq!(
        inline("Run `x`, [then this](a/b-1) now"),
        vec![
            Inline::Plain("Run ".into()),
            Inline::Term("x".into()),
            Inline::Plain(", ".into()),
            Inline::Link {
                text: "then this".into(),
                target: "a/b-1".into()
            },
            Inline::Plain(" now".into()),
        ]
    );
}

#[test]
fn link_inside_a_term_is_not_a_link() {
    assert_eq!(inline("`[a](b)`"), vec![Inline::Term("[a](b)".into())]);
}

#[test]
fn links_in_node_prose_are_problems() {
    assert_only_problem(
        &with_body("See [it](a/b).\n"),
        problem(5, "links are allowed only in summaries, steps, and parts"),
    );
}

#[test]
fn data_file_reads_parts_and_checks_rules() {
    let (data, problems) = read_data(
        ".rosetta/data/network.md",
        "# Network\n\nOptional prose.\n\n## Connection table\n\nAllowed flows.\n\n- [Connection](data/connection)\n",
    );
    assert!(problems.is_empty());
    assert_eq!(data.len(), 1);
    assert_eq!(data[0].id, "data/connection-table");
    assert_eq!(data[0].kind, Kind::Data);
    assert_eq!(data[0].steps.len(), 1);
    assert_eq!(data[0].steps[0].links, vec!["data/connection"]);

    let (_, bad_parts) = read_data(
        ".rosetta/data/bad.md",
        "# Bad\n\n## Packet\n\nA packet.\n\n- its `5-tuple`\n- [A](area/op)\n- [B](data/b) extra\n\n1. Step.\n",
    );
    assert_eq!(
        bad_parts,
        vec![
            Problem {
                file: ".rosetta/data/bad.md".to_string(),
                line: 7,
                message: "a part must be exactly one link to data/<slug>".to_string(),
            },
            Problem {
                file: ".rosetta/data/bad.md".to_string(),
                line: 8,
                message: "a part must be exactly one link to data/<slug>".to_string(),
            },
            Problem {
                file: ".rosetta/data/bad.md".to_string(),
                line: 9,
                message: "a part must be exactly one link to data/<slug>".to_string(),
            },
            Problem {
                file: ".rosetta/data/bad.md".to_string(),
                line: 11,
                message: "data sections cannot have steps".to_string(),
            },
        ]
    );
}

#[test]
fn nested_item_without_colon_is_a_problem() {
    assert_only_problem(
        &with_procedure("Sum.\n\n1. Check it\n   1. Substep.\n"),
        problem(9, "a step with nested items must end with \":\""),
    );
}

#[test]
fn colon_without_nested_items_is_a_problem() {
    assert_only_problem(
        &with_procedure("Sum.\n\n1. Check it:\n2. Next.\n"),
        problem(9, "a step ending with \":\" needs nested items"),
    );
}

#[test]
fn free_control_phrases_and_standalone_otherwise_have_no_problem() {
    let procedure = only_procedure(&with_procedure(
        "Sum.\n\n1. All at once, or not at all:\n   1. Do x.\n2. Otherwise:\n   1. Do y.\n",
    ));
    assert_eq!(procedure.steps.len(), 2);
}
