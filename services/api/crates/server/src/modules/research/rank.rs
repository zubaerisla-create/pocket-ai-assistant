//! Hybrid search: word matching (BM25) and meaning (vectors), joined by rank,
//! then reordered by how much of the question each piece covers.

#![allow(clippy::cast_precision_loss)]

use std::collections::{HashMap, HashSet};

use super::text::words;

const K1: f32 = 1.2;
const B: f32 = 0.75;
/// The usual constant of reciprocal rank fusion.
const RRF_K: f32 = 60.0;
/// Below this, a piece with no shared word is about something else.
const MIN_SIMILARITY: f32 = 0.35;

pub struct Scored {
    pub index: usize,
    /// From 0 to about 1.
    pub score: f32,
}

/// `vectors`: the question's vector and one per text, when an embedding model runs.
/// `trust`: from 0 to 1 per text, for the source's quality and age.
#[must_use]
pub fn rank(
    question: &str,
    texts: &[&str],
    vectors: Option<(&[f32], &[Vec<f32>])>,
    trust: &[f32],
) -> Vec<Scored> {
    let query: Vec<String> = {
        let mut seen = HashSet::new();
        words(question)
            .into_iter()
            .filter(|word| seen.insert(word.clone()))
            .collect()
    };
    let docs: Vec<Vec<String>> = texts.iter().map(|text| words(text)).collect();
    let query = mend_typos(query, &docs);
    let bm25 = bm25(&query, &docs);
    let similarity: Option<Vec<f32>> = vectors.map(|(question, vectors)| {
        vectors
            .iter()
            .map(|vector| question.iter().zip(vector).map(|(a, b)| a * b).sum())
            .collect()
    });

    let by_words = ranks(&bm25);
    let by_meaning = similarity.as_deref().map(ranks);
    let lists = if by_meaning.is_some() { 2.0 } else { 1.0 };
    let best_fusion = lists / (RRF_K + 1.0);

    let mut scored: Vec<Scored> = (0..texts.len())
        .filter(|&index| {
            let close = similarity
                .as_ref()
                .is_some_and(|all| all[index] >= MIN_SIMILARITY);
            bm25[index] > 0.0 || close
        })
        .map(|index| {
            let mut fusion = 1.0 / (RRF_K + by_words[index] as f32);
            if let Some(ranks) = &by_meaning {
                fusion += 1.0 / (RRF_K + ranks[index] as f32);
            }
            let present: HashSet<&String> = docs[index].iter().collect();
            let covered = if query.is_empty() {
                0.0
            } else {
                query.iter().filter(|word| present.contains(word)).count() as f32
                    / query.len() as f32
            };
            let relevance = 0.6 * (fusion / best_fusion) + 0.4 * covered;
            let trust = trust.get(index).copied().unwrap_or(0.5);
            Scored {
                index,
                score: relevance * (0.7 + 0.3 * trust),
            }
        })
        .collect();
    scored.sort_by(|a, b| b.score.total_cmp(&a.score));
    scored
}

fn bm25(query: &[String], docs: &[Vec<String>]) -> Vec<f32> {
    let count = docs.len() as f32;
    let average = docs.iter().map(Vec::len).sum::<usize>() as f32 / count.max(1.0);
    let mut containing: HashMap<&str, f32> = HashMap::new();
    for doc in docs {
        let unique: HashSet<&str> = doc.iter().map(String::as_str).collect();
        for word in unique {
            *containing.entry(word).or_default() += 1.0;
        }
    }
    docs.iter()
        .map(|doc| {
            let length = doc.len() as f32;
            query
                .iter()
                .map(|word| {
                    let times = doc.iter().filter(|w| *w == word).count() as f32;
                    if times == 0.0 {
                        return 0.0;
                    }
                    let n = containing.get(word.as_str()).copied().unwrap_or(0.0);
                    let idf = ((count - n + 0.5) / (n + 0.5) + 1.0).ln();
                    idf * times * (K1 + 1.0)
                        / (times + K1 * (1.0 - B + B * length / average.max(1.0)))
                })
                .sum()
        })
        .collect()
}

/// A question word that no text has, such as "highesy", becomes the text word
/// one letter away from it that is used most, such as "highest".
fn mend_typos(query: Vec<String>, docs: &[Vec<String>]) -> Vec<String> {
    let mut uses: HashMap<&str, usize> = HashMap::new();
    for word in docs.iter().flatten() {
        *uses.entry(word.as_str()).or_default() += 1;
    }
    query
        .into_iter()
        .map(|word| {
            if uses.contains_key(word.as_str()) || word.chars().count() < MIN_TYPO_CHARS {
                return word;
            }
            uses.iter()
                .filter(|(known, _)| one_letter_apart(&word, known))
                .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
                .map_or(word, |(known, _)| (*known).to_owned())
        })
        .collect()
}

/// Words shorter than this are too easily mistaken for others.
const MIN_TYPO_CHARS: usize = 5;

/// One letter changed, added, removed or two neighbours swapped.
fn one_letter_apart(a: &str, b: &str) -> bool {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > 1 || a == b {
        return false;
    }
    let start = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (rest_a, rest_b) = (&a[start..], &b[start..]);
    match rest_a.len().cmp(&rest_b.len()) {
        std::cmp::Ordering::Equal => {
            rest_a[1..] == rest_b[1..]
                || (rest_a.len() >= 2
                    && rest_a[0] == rest_b[1]
                    && rest_a[1] == rest_b[0]
                    && rest_a[2..] == rest_b[2..])
        }
        std::cmp::Ordering::Greater => rest_a[1..] == *rest_b,
        std::cmp::Ordering::Less => *rest_a == rest_b[1..],
    }
}

/// 1 for the highest value, 2 for the next, and so on.
fn ranks(values: &[f32]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|a, b| values[*b].total_cmp(&values[*a]));
    let mut out = vec![0; values.len()];
    for (place, index) in order.into_iter().enumerate() {
        out[index] = place + 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typos_find_the_word_meant() {
        assert!(one_letter_apart("highesy", "highest"));
        assert!(!one_letter_apart("cirecket", "cricket"));
        assert!(one_letter_apart("indvidual", "individual"));
        assert!(one_letter_apart("recieve", "receive"));
        assert!(one_letter_apart("score", "store"));
        assert!(!one_letter_apart("highest", "highest"));
        let ranked = rank(
            "highesy score ipl",
            &[
                "Weather is sunny today in Dhaka",
                "The highest score in IPL is 287",
            ],
            None,
            &[0.5, 0.5],
        );
        assert_eq!(ranked[0].index, 1);
    }

    #[test]
    fn the_matching_text_comes_first() {
        let texts = [
            "Cricket: Bangladesh won the match by five wickets.",
            "The US dollar rate in Bangladesh rose to 122 taka today.",
            "Rice prices were steady in Dhaka markets.",
        ];
        let found = rank("dollar rate today", &texts, None, &[0.5; 3]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].index, 1);
    }

    #[test]
    fn meaning_finds_what_words_miss_and_trust_breaks_ties() {
        let texts = ["ডলারের দাম ১২২ টাকা", "Weather is hot", "ডলারের দাম ১২২ টাকা"];
        let question = [1.0, 0.0];
        let vectors = vec![vec![0.9, 0.1], vec![0.0, 1.0], vec![0.9, 0.1]];
        let found = rank(
            "dollar price",
            &texts,
            Some((&question, &vectors)),
            &[0.2, 0.5, 0.9],
        );
        let order: Vec<usize> = found.iter().map(|s| s.index).collect();
        assert_eq!(order, [2, 0]);
    }
}
