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
