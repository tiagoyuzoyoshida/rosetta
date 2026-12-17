use crate::map::{inline, Inline, Procedure, Step};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Same,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub text: String,
    pub mark: Mark,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorrectedStep {
    pub mark: Mark,
    pub words: Vec<Word>,
    pub steps: Vec<CorrectedStep>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Corrected {
    pub summary: Vec<Word>,
    pub steps: Vec<CorrectedStep>,
}

pub fn correct(before: Option<&Procedure>, now: Option<&Procedure>) -> Corrected {
    match (before, now) {
        (None, None) => Corrected {
            summary: Vec::new(),
            steps: Vec::new(),
        },
        (None, Some(now_proc)) => Corrected {
            summary: mark_words(&split_words(&now_proc.summary), Mark::Added),
            steps: now_proc
                .steps
                .iter()
                .map(|s| mark_step(s, Mark::Added))
                .collect(),
        },
        (Some(before_proc), None) => Corrected {
            summary: mark_words(&split_words(&before_proc.summary), Mark::Removed),
            steps: before_proc
                .steps
                .iter()
                .map(|s| mark_step(s, Mark::Removed))
                .collect(),
        },
        (Some(before_proc), Some(now_proc)) => Corrected {
            summary: diff_words(
                &split_words(&before_proc.summary),
                &split_words(&now_proc.summary),
            ),
            steps: align_steps(&before_proc.steps, &now_proc.steps),
        },
    }
}

pub(crate) fn split_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    for run in inline(text) {
        match run {
            Inline::Plain(plain) => push_non_whitespace(&plain, &mut current, &mut words),
            Inline::Term(term) => {
                let backticked = format!("`{term}`");
                push_non_whitespace(&backticked, &mut current, &mut words);
            }
            Inline::Link { text, target } => {
                current.push_str(&format!("[{text}]({target})"));
            }
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn push_non_whitespace(text: &str, current: &mut String, words: &mut Vec<String>) {
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !current.is_empty() {
                words.push(std::mem::take(current));
            }
        } else {
            current.push(ch);
        }
    }
}

fn mark_words(words: &[String], mark: Mark) -> Vec<Word> {
    words
        .iter()
        .map(|text| Word {
            text: text.clone(),
            mark,
        })
        .collect()
}

fn mark_step(step: &Step, mark: Mark) -> CorrectedStep {
    CorrectedStep {
        mark,
        words: mark_words(&split_words(&step.text), mark),
        steps: step.steps.iter().map(|s| mark_step(s, mark)).collect(),
    }
}

fn lcs_table<T, F>(a: &[T], b: &[T], eq: F) -> Vec<Vec<usize>>
where
    F: Fn(&T, &T) -> bool,
{
    let n = a.len();
    let m = b.len();
    let mut dp = vec![vec![0; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if eq(&a[i], &b[j]) {
                1 + dp[i + 1][j + 1]
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    dp
}

const TRAILING_PUNCT: [char; 6] = ['.', ',', ';', ':', '!', '?'];

fn words_equal(a: &str, b: &str) -> bool {
    a.trim_end_matches(TRAILING_PUNCT) == b.trim_end_matches(TRAILING_PUNCT)
}

fn diff_words(before: &[String], now: &[String]) -> Vec<Word> {
    let dp = lcs_table(before, now, |a, b| words_equal(a, b));
    let mut result = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < before.len() || j < now.len() {
        if i < before.len() && j < now.len() && words_equal(&before[i], &now[j]) {
            result.push(Word {
                text: now[j].clone(),
                mark: Mark::Same,
            });
            i += 1;
            j += 1;
        } else if i < before.len() && (j == now.len() || dp[i + 1][j] >= dp[i][j + 1]) {
            result.push(Word {
                text: before[i].clone(),
                mark: Mark::Removed,
            });
            i += 1;
        } else {
            result.push(Word {
                text: now[j].clone(),
                mark: Mark::Added,
            });
            j += 1;
        }
    }
    group_phrases(result)
}

fn group_phrases(words: Vec<Word>) -> Vec<Word> {
    let mut out = Vec::with_capacity(words.len());
    let mut i = 0;
    while i < words.len() {
        if words[i].mark == Mark::Same {
            out.push(words[i].clone());
            i += 1;
            continue;
        }
        let mut removed = Vec::new();
        let mut added = Vec::new();
        loop {
            while i < words.len() && words[i].mark != Mark::Same {
                match words[i].mark {
                    Mark::Removed => removed.push(words[i].clone()),
                    Mark::Added => added.push(words[i].clone()),
                    Mark::Same => unreachable!(),
                }
                i += 1;
            }
            let mut k = i;
            while k < words.len() && words[k].mark == Mark::Same {
                k += 1;
            }
            if k < words.len() && k - i <= 2 {
                for w in &words[i..k] {
                    removed.push(Word {
                        text: w.text.clone(),
                        mark: Mark::Removed,
                    });
                    added.push(Word {
                        text: w.text.clone(),
                        mark: Mark::Added,
                    });
                }
                i = k;
            } else {
                break;
            }
        }
        out.extend(removed);
        out.extend(added);
    }
    out
}

fn steps_match(before: &Step, now: &Step) -> bool {
    let a = split_words(&before.text);
    let b = split_words(&now.text);
    let max_len = a.len().max(b.len());
    if max_len == 0 {
        return true;
    }
    let lcs_len = lcs_table(&a, &b, |x, y| words_equal(x, y))[0][0];
    lcs_len * 2 >= max_len
}

fn align_steps(before: &[Step], now: &[Step]) -> Vec<CorrectedStep> {
    let dp = lcs_table(before, now, steps_match);
    let mut result = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < before.len() || j < now.len() {
        if i < before.len() && j < now.len() && steps_match(&before[i], &now[j]) {
            let words = diff_words(&split_words(&before[i].text), &split_words(&now[j].text));
            let sub_steps = align_steps(&before[i].steps, &now[j].steps);
            result.push(CorrectedStep {
                mark: Mark::Same,
                words,
                steps: sub_steps,
            });
            i += 1;
            j += 1;
        } else if i < before.len() && (j == now.len() || dp[i + 1][j] >= dp[i][j + 1]) {
            result.push(mark_step(&before[i], Mark::Removed));
            i += 1;
        } else {
            result.push(mark_step(&now[j], Mark::Added));
            j += 1;
        }
    }
    result
}
