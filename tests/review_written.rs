use rosetta::map::{Kind, Procedure, Step};
use rosetta::review::{parse_corrections, written_corrected, Mark, Word};

fn step(text: &str, steps: Vec<Step>) -> Step {
    Step {
        text: text.to_string(),
        line: 1,
        links: Vec::new(),
        steps,
    }
}

fn proc_with(summary: &str, steps: Vec<Step>) -> Procedure {
    Procedure {
        id: "core/op".into(),
        name: "Op".into(),
        file: ".rosetta/areas/core.md".into(),
        line: 1,
        summary: summary.into(),
        steps,
        kind: Kind::Operation,
    }
}

fn w(text: &str, mark: Mark) -> Word {
    Word {
        text: text.into(),
        mark,
    }
}

#[test]
fn parse_corrections_splits_two_sections() {
    let text = "\
Intro ignored.

## core/op

Summary here.

1. First step.

## data/item

Data summary.

- [Part](data/part)
";
    let sections = parse_corrections(text);
    assert_eq!(sections.len(), 2);
    assert_eq!(sections["core/op"], "Summary here.\n\n1. First step.");
    assert_eq!(
        sections["data/item"],
        "Data summary.\n\n- [Part](data/part)"
    );
}

#[test]
fn phrase_level_correction_passes_and_keeps_agent_grouping() {
    let before = proc_with(
        "Reads config from the disk file.",
        vec![step("Load the input from disk.", vec![])],
    );
    let after = proc_with(
        "Reads config from memory.",
        vec![step("Load the input from memory.", vec![])],
    );
    // Agent groups "from the disk file." -> "from memory." as one phrase, keeping "from" inside.
    let body = "\
Reads config [-from the disk file.-] {+from memory.+}

1. Load the input [-from disk.-] {+from memory.+}
";
    let corrected = written_corrected(body, &before, &after).expect("should pass");
    assert_eq!(
        corrected.summary,
        vec![
            w("Reads", Mark::Same),
            w("config", Mark::Same),
            w("from", Mark::Removed),
            w("the", Mark::Removed),
            w("disk", Mark::Removed),
            w("file.", Mark::Removed),
            w("from", Mark::Added),
            w("memory.", Mark::Added),
        ]
    );
    assert_eq!(corrected.steps.len(), 1);
    assert_eq!(corrected.steps[0].mark, Mark::Same);
    assert_eq!(
        corrected.steps[0].words,
        vec![
            w("Load", Mark::Same),
            w("the", Mark::Same),
            w("input", Mark::Same),
            w("from", Mark::Removed),
            w("disk.", Mark::Removed),
            w("from", Mark::Added),
            w("memory.", Mark::Added),
        ]
    );
}

#[test]
fn dropping_removed_word_fails() {
    let before = proc_with("Transform with the old FFT.", vec![]);
    let after = proc_with("Transform with the CWT.", vec![]);
    let body = "Transform with the [-FFT.-] {+CWT.+}";
    assert_eq!(written_corrected(body, &before, &after), None);
}

#[test]
fn inventing_added_word_fails() {
    let before = proc_with("Transform with the FFT.", vec![]);
    let after = proc_with("Transform with the CWT.", vec![]);
    let body = "Transform with the [-FFT.-] {+fast CWT.+}";
    assert_eq!(written_corrected(body, &before, &after), None);
}

#[test]
fn whole_removed_and_added_step_lines_pass() {
    let before = proc_with(
        "Summary.",
        vec![step("Keep first.", vec![]), step("Old second.", vec![])],
    );
    let after = proc_with(
        "Summary.",
        vec![step("Keep first.", vec![]), step("New second.", vec![])],
    );
    let body = "\
Summary.

1. Keep first.
[-2. Old second.-]
{+2. New second.+}
";
    let corrected = written_corrected(body, &before, &after).expect("should pass");
    assert_eq!(corrected.steps.len(), 3);
    assert_eq!(corrected.steps[0].mark, Mark::Same);
    assert_eq!(corrected.steps[1].mark, Mark::Removed);
    assert_eq!(
        corrected.steps[1].words,
        vec![w("Old", Mark::Removed), w("second.", Mark::Removed)]
    );
    assert_eq!(corrected.steps[2].mark, Mark::Added);
    assert_eq!(
        corrected.steps[2].words,
        vec![w("New", Mark::Added), w("second.", Mark::Added)]
    );
}

#[test]
fn nested_step_passes() {
    let before = proc_with(
        "Summary.",
        vec![step("Validate:", vec![step("Check length.", vec![])])],
    );
    let after = proc_with(
        "Summary.",
        vec![step(
            "Validate:",
            vec![
                step("Check length.", vec![]),
                step("Check encoding.", vec![]),
            ],
        )],
    );
    let body = "\
Summary.

1. Validate:
    1. Check length.
    {+2. Check encoding.+}
";
    let corrected = written_corrected(body, &before, &after).expect("should pass");
    assert_eq!(corrected.steps.len(), 1);
    assert_eq!(corrected.steps[0].steps.len(), 2);
    assert_eq!(corrected.steps[0].steps[0].mark, Mark::Same);
    assert_eq!(corrected.steps[0].steps[1].mark, Mark::Added);
}

#[test]
fn unbalanced_marker_fails() {
    let before = proc_with("Transform with FFT.", vec![]);
    let after = proc_with("Transform with CWT.", vec![]);
    let body = "Transform with [-FFT. {+CWT.+}";
    assert_eq!(written_corrected(body, &before, &after), None);
}

#[test]
fn data_parts_pass() {
    let before = Procedure {
        id: "data/packet".into(),
        name: "Packet".into(),
        file: ".rosetta/data/packet.md".into(),
        line: 1,
        summary: "A network packet.".into(),
        steps: vec![step("[Header](data/header)", vec![])],
        kind: Kind::Data,
    };
    let after = Procedure {
        id: "data/packet".into(),
        name: "Packet".into(),
        file: ".rosetta/data/packet.md".into(),
        line: 1,
        summary: "A routed packet.".into(),
        steps: vec![
            step("[Header](data/header)", vec![]),
            step("[Payload](data/payload)", vec![]),
        ],
        kind: Kind::Data,
    };
    let body = "\
A [-network-] {+routed+} packet.

- [Header](data/header)
- {+[Payload](data/payload)+}
";
    let corrected = written_corrected(body, &before, &after).expect("should pass");
    assert_eq!(corrected.steps.len(), 2);
    assert_eq!(corrected.steps[0].mark, Mark::Same);
    assert_eq!(corrected.steps[1].mark, Mark::Added);
}
