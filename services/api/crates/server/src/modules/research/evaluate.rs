//! Checks a finished answer against its evidence: are its numbers in the
//! sources, does it cite them, and did it skip a disagreement.

use std::collections::HashSet;

use super::text::{numbers, words};

#[derive(Debug, PartialEq, Eq)]
pub struct Review {
    /// Empty when nothing looks wrong.
    pub notes: Vec<String>,
    pub cited: usize,
    /// Numbers in the answer that no source has: probably made up.
    pub unsupported: Vec<String>,
}

/// `conflicts`: the numbers sources disagree on, as pairs of differing values.
#[must_use]
pub fn review(
    question: &str,
    answer: &str,
    sources: usize,
    evidence: &str,
    conflicts: &[Vec<String>],
) -> Review {
    let mut notes = Vec::new();
    let cited = citations(answer);
    let wrong: Vec<String> = cited
        .iter()
        .filter(|n| **n == 0 || **n > sources)
        .map(|n| format!("[{n}]"))
        .collect();
    if !wrong.is_empty() {
        notes.push(format!(
            "Points to sources that do not exist: {}",
            wrong.join(", ")
        ));
    }
    if sources > 0 && cited.is_empty() {
        notes.push("Does not say which source each fact came from.".to_owned());
    }

    let known: HashSet<String> = numbers(evidence)
        .into_iter()
        .chain(numbers(question))
        .map(|(_, number)| number)
        .collect();
    let unsupported: Vec<String> = numbers(&strip_citations(answer))
        .into_iter()
        .map(|(_, number)| number)
        .filter(|number| number.len() >= 2 && !known.contains(number))
        .collect::<HashSet<_>>()
        .into_iter()
        .take(4)
        .collect();
    let mut unsupported = if sources > 0 { unsupported } else { Vec::new() };
    unsupported.sort();
    if !unsupported.is_empty() {
        let shown = unsupported.clone();
        notes.push(format!(
            "Numbers not found in the sources: {}",
            shown.join(", ")
        ));
    }

    let said: HashSet<String> = numbers(answer).into_iter().map(|(_, n)| n).collect();
    for values in conflicts {
        let mentioned = values.iter().filter(|value| said.contains(*value)).count();
        if mentioned == 1 {
            notes.push(format!(
                "Sources disagree ({}), but the answer gives only one.",
                values.join(" vs ")
            ));
        }
    }

    if sources > 0 {
        let evidence_words: HashSet<String> = words(evidence).into_iter().collect();
        let missing: Vec<String> = words(question)
            .into_iter()
            .filter(|word| word.chars().count() > 3 && !evidence_words.contains(word))
            .take(3)
            .collect();
        if !missing.is_empty() {
            notes.push(format!(
                "The sources said little about: {}",
                missing.join(", ")
            ));
        }
    }
    Review {
        notes,
        cited: cited.len(),
        unsupported,
    }
}

/// Source numbers such as 2 in "[2]", once each.
fn citations(text: &str) -> Vec<usize> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('[') {
        rest = &rest[start + 1..];
        let Some(end) = rest.find(']') else { break };
        for part in rest[..end].split(',') {
            if let Ok(n) = part.trim().parse::<usize>()
                && !found.contains(&n)
            {
                found.push(n);
            }
        }
    }
    found
}

fn strip_citations(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('[') {
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        match after.find(']') {
            Some(end)
                if after[1..end]
                    .chars()
                    .all(|c| c.is_ascii_digit() || c == ',' || c == ' ') =>
            {
                rest = &after[end + 1..];
            }
            _ => {
                out.push('[');
                rest = &after[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_good_answer_has_no_notes() {
        let found = review(
            "dollar rate today",
            "The dollar rate is 122 taka [1], same as yesterday [2].",
            2,
            "dollar rate 122 taka today",
            &[],
        );
        assert_eq!(
            found,
            Review {
                unsupported: vec![],
                notes: vec![],
                cited: 2
            }
        );
    }

    #[test]
    fn problems_are_noted() {
        let found = review(
            "dollar rate today",
            "The dollar rate is 130 taka [3].",
            2,
            "dollar 122 taka; dollar 125 taka",
            &[vec!["122".into(), "125".into()]],
        );
        assert_eq!(
            found.notes,
            [
                "Points to sources that do not exist: [3]",
                "Numbers not found in the sources: 130",
                "The sources said little about: rate, today",
            ]
        );
        let uncited = review(
            "x",
            "Answer 122 [1, 2].",
            0,
            "",
            &[vec!["122".into(), "125".into()]],
        );
        assert_eq!(uncited.notes.len(), 2);
    }
}
