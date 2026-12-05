//! Checks evidence before the AI sees it: who says it, whether others agree,
//! where sources disagree, and how old it is.

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;

use super::text::numbers;

const TRUSTED: &[&str] = &[
    "wikipedia.org",
    "bbc.com",
    "bbc.co.uk",
    "reuters.com",
    "apnews.com",
    "aljazeera.com",
    "theguardian.com",
    "nytimes.com",
    "bloomberg.com",
    "ft.com",
    "economist.com",
    "nature.com",
    "who.int",
    "un.org",
    "worldbank.org",
    "imf.org",
    "prothomalo.com",
    "thedailystar.net",
    "bdnews24.com",
    "dhakatribune.com",
    "tbsnews.net",
    "bb.org.bd",
    "banglanews24.com",
    "jugantor.com",
    "kalerkantho.com",
    "ittefaq.com.bd",
    "samakal.com",
    "bonikbarta.com",
    "newagebd.net",
    "britannica.com",
    "developer.mozilla.org",
    "docs.rs",
    "python.org",
    "espncricinfo.com",
    "cricbuzz.com",
    "timeanddate.com",
    "xe.com",
    "investing.com",
];
const WEAK: &[&str] = &[
    "pinterest.",
    "quora.com",
    "facebook.com",
    "tiktok.com",
    "instagram.com",
    "x.com",
    "twitter.com",
    "blogspot.",
    "medium.com",
    "answers.",
    "scribd.com",
];
/// Older than this is not fresh for questions about now.
const FRESH_DAYS: i64 = 7;

/// Where a domain's facts usually stand, from 0 to 1.
#[must_use]
pub fn quality(site: &str) -> f32 {
    let site = site.trim_start_matches("www.");
    let ends = |list: &[&str]| {
        list.iter().any(|known| {
            if known.ends_with('.') {
                site.starts_with(known) || site.contains(&format!(".{known}"))
            } else {
                site == *known || site.ends_with(&format!(".{known}"))
            }
        })
    };
    if site.ends_with(".gov")
        || site.contains(".gov.")
        || site.ends_with(".edu")
        || site.contains(".edu.")
        || site.contains(".ac.")
        || site.ends_with(".int")
        || ends(TRUSTED)
    {
        0.9
    } else if ends(WEAK) {
        0.3
    } else {
        0.55
    }
}

#[must_use]
pub fn quality_label(score: f32) -> &'static str {
    if score >= 0.85 {
        "trusted"
    } else if score <= 0.35 {
        "weak"
    } else {
        "unknown"
    }
}

/// A piece of evidence on its way to the AI.
pub struct Evidence<'a> {
    pub site: &'a str,
    pub text: &'a str,
    pub published: Option<NaiveDate>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Check {
    /// Numbers that two or more sites agree on.
    pub agreed: Vec<String>,
    /// Such as "dollar: 122 (a.com) vs 125 (b.com)".
    pub conflicts: Vec<String>,
    /// The differing numbers of each conflict, such as ["122", "125"].
    pub disputed: Vec<Vec<String>>,
    pub newest: Option<NaiveDate>,
    /// True when the question is about now and every dated source is older than a week.
    pub stale: bool,
}

#[must_use]
pub fn check(evidence: &[Evidence<'_>], needs_fresh: bool, today: NaiveDate) -> Check {
    // word -> number -> sites
    let mut said: BTreeMap<String, BTreeMap<String, BTreeSet<&str>>> = BTreeMap::new();
    for piece in evidence {
        for (word, number) in numbers(piece.text) {
            // Years and tiny numbers say little.
            if word.is_empty() || number.len() < 2 || is_year(&number) {
                continue;
            }
            said.entry(word)
                .or_default()
                .entry(number)
                .or_default()
                .insert(piece.site);
        }
    }
    let mut out = Check::default();
    for (word, values) in &said {
        for (number, sites) in values {
            if sites.len() >= 2 {
                out.agreed.push(format!("{word} {number}"));
            }
        }
        // Different numbers after the same word, from different sites.
        let by_site: Vec<(&String, &&str)> = values
            .iter()
            .flat_map(|(number, sites)| sites.iter().map(move |site| (number, site)))
            .collect();
        let differing = values.len() >= 2
            && by_site
                .iter()
                .any(|(n1, s1)| by_site.iter().any(|(n2, s2)| n1 != n2 && s1 != s2));
        if differing && out.conflicts.len() < 3 {
            let shown: Vec<String> = values
                .iter()
                .take(3)
                .map(|(number, sites)| {
                    let site = sites.iter().next().copied().unwrap_or("");
                    format!("{number} ({site})")
                })
                .collect();
            out.conflicts
                .push(format!("{word}: {}", shown.join(" vs ")));
            out.disputed.push(values.keys().cloned().collect());
        }
    }
    out.agreed.truncate(5);
    out.newest = evidence.iter().filter_map(|piece| piece.published).max();
    // Undated sources are not called old: many news pages show no date.
    out.stale = needs_fresh
        && out
            .newest
            .is_some_and(|newest| (today - newest).num_days() > FRESH_DAYS);
    out
}

fn is_year(number: &str) -> bool {
    number.len() == 4
        && number
            .parse::<u32>()
            .is_ok_and(|year| (1900..=2100).contains(&year))
}

/// From 0 to 1: newer is better when the question is about now.
#[must_use]
pub fn freshness(published: Option<NaiveDate>, needs_fresh: bool, today: NaiveDate) -> f32 {
    if !needs_fresh {
        return 0.5;
    }
    match published.map(|date| (today - date).num_days()) {
        Some(days) if days <= 2 => 1.0,
        Some(days) if days <= FRESH_DAYS => 0.8,
        Some(days) if days <= 31 => 0.5,
        Some(_) => 0.2,
        None => 0.4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(d: u32) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(2026, 12, d)
    }

    #[test]
    fn sites_have_a_quality() {
        assert!((quality("www.bbc.com") - 0.9).abs() < f32::EPSILON);
        assert!((quality("bangladesh.gov.bd") - 0.9).abs() < f32::EPSILON);
        assert!((quality("someone.blogspot.com") - 0.3).abs() < f32::EPSILON);
        assert!((quality("random-site.xyz") - 0.55).abs() < f32::EPSILON);
    }

    #[test]
    fn agreement_conflicts_and_age() {
        let evidence = [
            Evidence {
                site: "a.com",
                text: "In 2026 the dollar 122 taka",
                published: day(1),
            },
            Evidence {
                site: "b.com",
                text: "dollar 122 taka today",
                published: day(3),
            },
            Evidence {
                site: "c.com",
                text: "dollar 125 taka",
                published: None,
            },
        ];
        let found = check(
            &evidence,
            true,
            NaiveDate::from_ymd_opt(2026, 12, 4).unwrap(),
        );
        assert_eq!(found.agreed, ["taka 122"]);
        assert_eq!(found.conflicts, ["taka: 122 (a.com) vs 125 (c.com)"]);
        assert_eq!(found.newest, day(3));
        assert!(!found.stale);
        let old = check(
            &evidence[..1],
            true,
            NaiveDate::from_ymd_opt(2026, 12, 30).unwrap(),
        );
        assert!(old.stale);
    }
}
