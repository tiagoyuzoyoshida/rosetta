use rosetta::map::{Kind, Procedure, Step};
use rosetta::review::{correct, Mark, Word};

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
fn word_diff_replaces_fft_with_cwt() {
    let before = proc_with("Transform with the FFT.", vec![]);
    let now = proc_with("Transform with the CWT.", vec![]);
    let out = correct(Some(&before), Some(&now));
    assert_eq!(
        out.summary,
        vec![
            w("Transform", Mark::Same),
            w("with", Mark::Same),
            w("the", Mark::Same),
            w("FFT.", Mark::Removed),
            w("CWT.", Mark::Added),
        ]
    );
}

#[test]
fn replaced_link_counts_as_one_word_each() {
    let before = proc_with("Use [the old job](core/old) now.", vec![]);
    let now = proc_with("Use [the new job](core/new) now.", vec![]);
    let out = correct(Some(&before), Some(&now));
    assert_eq!(
        out.summary,
        vec![
            w("Use", Mark::Same),
            w("[the old job](core/old)", Mark::Removed),
            w("[the new job](core/new)", Mark::Added),
            w("now.", Mark::Same),
        ]
    );
}

#[test]
fn four_steps_with_second_replaced_gives_same_removed_added_same_same() {
    let before = proc_with(
        "Summary.",
        vec![
            step("Load the input file from disk.", vec![]),
            step("Run the legacy FFT transform.", vec![]),
            step("Write the output table to stdout.", vec![]),
            step("Return zero on success.", vec![]),
        ],
    );
    let now = proc_with(
        "Summary.",
        vec![
            step("Load the input file from memory.", vec![]),
            step("Compute wavelet coefficients across scales.", vec![]),
            step("Write the output table to file.", vec![]),
            step("Return zero on completion.", vec![]),
        ],
    );
    let out = correct(Some(&before), Some(&now));
    assert_eq!(out.steps.len(), 5);
    assert_eq!(out.steps[0].mark, Mark::Same);
    assert_eq!(out.steps[1].mark, Mark::Removed);
    assert_eq!(out.steps[2].mark, Mark::Added);
    assert_eq!(out.steps[3].mark, Mark::Same);
    assert_eq!(out.steps[4].mark, Mark::Same);
    assert!(out.steps[0].words.iter().any(|w| w.mark == Mark::Removed));
    assert!(out.steps[0].words.iter().any(|w| w.mark == Mark::Added));
}

#[test]
fn nested_step_added_under_matched_step() {
    let before = proc_with(
        "Summary.",
        vec![step(
            "Validate the input.",
            vec![step("Check length.", vec![])],
        )],
    );
    let now = proc_with(
        "Summary.",
        vec![step(
            "Validate the input.",
            vec![
                step("Check length.", vec![]),
                step("Check encoding.", vec![]),
            ],
        )],
    );
    let out = correct(Some(&before), Some(&now));
    assert_eq!(out.steps.len(), 1);
    assert_eq!(out.steps[0].mark, Mark::Same);
    assert_eq!(out.steps[0].steps.len(), 2);
    assert_eq!(out.steps[0].steps[0].mark, Mark::Same);
    assert_eq!(out.steps[0].steps[1].mark, Mark::Added);
}

#[test]
fn none_before_marks_all_added_and_none_now_marks_all_removed() {
    let p = proc_with(
        "Does work.",
        vec![step("Step one.", vec![step("Sub one.", vec![])])],
    );
    let added = correct(None, Some(&p));
    assert!(added.summary.iter().all(|w| w.mark == Mark::Added));
    assert_eq!(added.steps[0].mark, Mark::Added);
    assert_eq!(added.steps[0].steps[0].mark, Mark::Added);

    let removed = correct(Some(&p), None);
    assert!(removed.summary.iter().all(|w| w.mark == Mark::Removed));
    assert_eq!(removed.steps[0].mark, Mark::Removed);
    assert_eq!(removed.steps[0].steps[0].mark, Mark::Removed);
}

#[test]
fn equal_pages_give_only_same() {
    let p = proc_with("Same summary.", vec![step("Same step.", vec![])]);
    let out = correct(Some(&p), Some(&p));
    assert!(out.summary.iter().all(|w| w.mark == Mark::Same));
    assert_eq!(out.steps.len(), 1);
    assert_eq!(out.steps[0].mark, Mark::Same);
    assert!(out.steps[0].words.iter().all(|w| w.mark == Mark::Same));
}

#[test]
fn link_keeps_trailing_punctuation_in_same_word() {
    let p = proc_with("Call [helper](a/helper).", vec![]);
    let out = correct(None, Some(&p));
    assert_eq!(
        out.summary,
        vec![
            w("Call", Mark::Added),
            w("[helper](a/helper).", Mark::Added),
        ]
    );
}

#[test]
fn link_with_spaces_and_trailing_comma_is_one_word() {
    let p = proc_with("[the model](d/model),", vec![]);
    let out = correct(None, Some(&p));
    assert_eq!(out.summary, vec![w("[the model](d/model),", Mark::Added)]);
}

#[test]
fn step_with_changed_link_target_and_punctuation_is_one_removed_and_one_added_word() {
    let before = proc_with("Summary.", vec![step("Call [helper](a/old).", vec![])]);
    let now = proc_with("Summary.", vec![step("Call [helper](a/new).", vec![])]);
    let out = correct(Some(&before), Some(&now));
    assert_eq!(out.steps.len(), 1);
    assert_eq!(out.steps[0].mark, Mark::Same);
    assert_eq!(
        out.steps[0].words,
        vec![
            w("Call", Mark::Same),
            w("[helper](a/old).", Mark::Removed),
            w("[helper](a/new).", Mark::Added),
        ]
    );
}

#[test]
fn phrase_grouping_merges_short_kept_runs_between_changes() {
    let before = proc_with("reports a and b.", vec![]);
    let now = proc_with("reports a, b, and c with d.", vec![]);
    let out = correct(Some(&before), Some(&now));
    assert_eq!(
        out.summary,
        vec![
            w("reports", Mark::Same),
            w("a,", Mark::Same),
            w("and", Mark::Removed),
            w("b,", Mark::Removed),
            w("b,", Mark::Added),
            w("and", Mark::Added),
            w("c", Mark::Added),
            w("with", Mark::Added),
            w("d.", Mark::Added),
        ]
    );
}

#[test]
fn phrase_grouping_keeps_distant_changes_separate() {
    let before = proc_with("Use old one two three four five six alpha.", vec![]);
    let now = proc_with("Use new one two three four five six beta.", vec![]);
    let out = correct(Some(&before), Some(&now));
    assert_eq!(
        out.summary,
        vec![
            w("Use", Mark::Same),
            w("old", Mark::Removed),
            w("new", Mark::Added),
            w("one", Mark::Same),
            w("two", Mark::Same),
            w("three", Mark::Same),
            w("four", Mark::Same),
            w("five", Mark::Same),
            w("six", Mark::Same),
            w("alpha.", Mark::Removed),
            w("beta.", Mark::Added),
        ]
    );
}

#[test]
fn single_changed_link_in_step_keeps_surrounding_words_same() {
    let before = proc_with("Summary.", vec![step("Do [x](a/x) now.", vec![])]);
    let now = proc_with("Summary.", vec![step("Do [y](a/y) now.", vec![])]);
    let out = correct(Some(&before), Some(&now));
    assert_eq!(out.steps.len(), 1);
    assert_eq!(
        out.steps[0].words,
        vec![
            w("Do", Mark::Same),
            w("[x](a/x)", Mark::Removed),
            w("[y](a/y)", Mark::Added),
            w("now.", Mark::Same),
        ]
    );
}

#[test]
fn trailing_punctuation_only_diff_keeps_after_word_as_same() {
    let before = proc_with("the results are reported.", vec![]);
    let now = proc_with("the results are reported, as text.", vec![]);
    let out = correct(Some(&before), Some(&now));
    assert_eq!(
        out.summary,
        vec![
            w("the", Mark::Same),
            w("results", Mark::Same),
            w("are", Mark::Same),
            w("reported,", Mark::Same),
            w("as", Mark::Added),
            w("text.", Mark::Added),
        ]
    );

    let before_link = proc_with("See [x](a/x).", vec![]);
    let now_link = proc_with("See [x](a/x),", vec![]);
    let link_out = correct(Some(&before_link), Some(&now_link));
    assert_eq!(
        link_out.summary,
        vec![w("See", Mark::Same), w("[x](a/x),", Mark::Same)]
    );
}
