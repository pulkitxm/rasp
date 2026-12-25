use std::cmp::Ordering;

use crate::config::similar::levenshtein;

const PREFIX: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Letters {
    once: u64,
    twice: u64,
}

impl Letters {
    fn new(chars: &[char]) -> Self {
        let mut letters = Self::default();
        for &c in chars {
            let bit = 1 << (u32::from(c) % 64);
            letters.twice |= letters.once & bit;
            letters.once |= bit;
        }
        letters
    }

    const fn missing_in(self, other: Self) -> usize {
        ((self.once & !other.once).count_ones() + (self.twice & !other.twice).count_ones()) as usize
    }
}

#[derive(Debug)]
struct Word<'a> {
    text: &'a str,
    order: usize,
    length: usize,
    start: [char; PREFIX],
    letters: Letters,
    is_normal: bool,
}

#[derive(Debug)]
pub struct SimilarNames<'a> {
    words: Vec<Word<'a>>,
}

struct Query<'q> {
    input: &'q str,
    chars: Vec<char>,
    start: [char; PREFIX],
    letters: Letters,
    threshold: f64,
    distance: usize,
}

type Best<'a> = Option<(f64, usize, &'a str)>;

impl<'a> SimilarNames<'a> {
    #[must_use]
    pub fn new(names: impl IntoIterator<Item = &'a str>) -> Self {
        let words = names.into_iter().enumerate().map(|(order, text)| {
            let chars: Vec<char> = text.chars().collect();
            Word {
                text,
                order,
                length: chars.len(),
                start: start(&chars),
                letters: Letters::new(&chars),
                is_normal: normalize(text) == chars,
            }
        });
        let mut words: Vec<_> = words.collect();
        words.sort_unstable_by_key(|word| (word.length, word.start, word.order));
        Self { words }
    }

    #[must_use]
    pub fn find(&self, input: &str) -> Option<&'a str> {
        let chars = normalize(input);
        let query = Query {
            input,
            start: start(&chars),
            letters: Letters::new(&chars),
            threshold: if chars.len() > 3 { 0.834 } else { 0.77 },
            distance: chars.len().div_ceil(4),
            chars,
        };
        self.search(&query, true)
            .or_else(|| self.search(&query, false))
            .map(|(_, _, name)| name)
    }

    fn search(&self, query: &Query<'_>, is_near: bool) -> Best<'a> {
        let groups = || self.words.chunk_by(|a, b| a.length == b.length);
        let mut best = None;
        for shared in (0..=PREFIX).rev() {
            for group in groups() {
                let near = with_prefix(group, query, shared);
                let nearer = if shared < PREFIX {
                    with_prefix(group, query, shared + 1)
                } else {
                    near.end..near.end
                };
                query.scan(&group[near.start..nearer.start], shared, is_near, &mut best);
                query.scan(&group[nearer.end..near.end], shared, is_near, &mut best);
            }
        }
        best
    }
}

fn with_prefix(group: &[Word<'_>], query: &Query<'_>, shared: usize) -> std::ops::Range<usize> {
    let order = |word: &Word<'_>| word.start[..shared].cmp(&query.start[..shared]);
    let begin = group.partition_point(|word| order(word) == Ordering::Less);
    let end = group.partition_point(|word| order(word) != Ordering::Greater);
    begin..end
}

impl Query<'_> {
    fn scan<'a>(&self, words: &[Word<'a>], shared: usize, is_near: bool, best: &mut Best<'a>) {
        let Some(length) = words.first().map(|word| word.length) else {
            return;
        };
        let own = self.chars.len();
        let needed = |floor: f64| {
            let mut common = own.min(length) + 1;
            while common > 0 && highest_score(own, length, common - 1, shared) >= floor {
                common -= 1;
            }
            common
        };
        let near_floor = own.max(length).saturating_sub(self.distance);
        let floors = |best: &Best<'a>| {
            let score = best.as_ref().map_or(0.0, |found| found.0);
            let normal = needed(score.max(self.threshold));
            let normal = if is_near {
                normal.max(near_floor)
            } else {
                normal
            };
            (normal, needed(score))
        };
        let (mut normal, mut other) = floors(best);
        if own.min(length) < normal.min(other) {
            return;
        }
        for word in words {
            let common = (length.saturating_sub(word.letters.missing_in(self.letters)))
                .min(own.saturating_sub(self.letters.missing_in(word.letters)));
            if common < (if word.is_normal { normal } else { other }) {
                continue;
            }
            if let Some(score) = self.score(word, is_near)
                && best
                    .as_ref()
                    .is_none_or(|found| (found.0, found.1) < (score, word.order))
            {
                *best = Some((score, word.order, word.text));
                (normal, other) = floors(best);
            }
        }
    }

    fn score(&self, word: &Word<'_>, is_near: bool) -> Option<f64> {
        if word.text == self.input {
            return None;
        }
        let normal = normalize(word.text);
        if jaro_winkler(&normal, &self.chars) < self.threshold {
            return None;
        }
        let distance = levenshtein(&normal, &self.chars);
        let is_similar = if is_near {
            distance <= self.distance
        } else {
            distance < self.chars.len().min(normal.len())
        };
        let chars: Vec<char> = word.text.chars().collect();
        is_similar.then(|| jaro_winkler(&chars, &self.chars))
    }
}

fn start(chars: &[char]) -> [char; PREFIX] {
    let mut start = ['\0'; PREFIX];
    for (place, &c) in start.iter_mut().zip(chars) {
        *place = c;
    }
    start
}

fn normalize(text: &str) -> Vec<char> {
    text.to_lowercase().chars().filter(|c| *c != '@').collect()
}

fn highest_score(own: usize, other: usize, common: usize, shared: usize) -> f64 {
    let is_reordered = shared < PREFIX && shared < own && common == own && common == other;
    let swaps = usize::from(is_reordered);
    with_prefix_bonus(similarity(own, other, common, swaps), shared) + 1e-9
}

fn similarity(own: usize, other: usize, common: usize, swaps: usize) -> f64 {
    if common == 0 {
        return 0.0;
    }
    let (own, other, common, swaps) = (own as f64, other as f64, common as f64, swaps as f64);
    (common / own + common / other + (common - swaps) / common) / 3.0
}

fn with_prefix_bonus(similarity: f64, shared: usize) -> f64 {
    if similarity > 0.7 {
        similarity + shared as f64 * 0.1 * (1.0 - similarity)
    } else {
        similarity
    }
}

fn jaro(a: &[char], b: &[char]) -> f64 {
    let (a, b) = if a.len() > b.len() { (b, a) } else { (a, b) };
    let range = (b.len() / 2).saturating_sub(1);
    let mut used = vec![false; b.len()];
    let mut left = Vec::with_capacity(a.len());
    for (i, c) in a.iter().enumerate() {
        let window = i.saturating_sub(range)..(i + range + 1).min(b.len());
        if let Some(j) = window.into_iter().find(|&j| !used[j] && b[j] == *c) {
            used[j] = true;
            left.push(c);
        }
    }
    let right = b
        .iter()
        .zip(&used)
        .filter(|(_, used)| **used)
        .map(|(c, _)| c);
    let swaps = left.iter().zip(right).filter(|(a, b)| **a != *b).count() / 2;
    similarity(a.len(), b.len(), left.len(), swaps)
}

fn jaro_winkler(a: &[char], b: &[char]) -> f64 {
    let shared = a
        .iter()
        .zip(b)
        .take(PREFIX)
        .take_while(|(a, b)| a == b)
        .count();
    with_prefix_bonus(jaro(a, b), shared)
}

#[cfg(test)]
mod tests {
    use super::SimilarNames;
    use crate::config::similar::corrections;

    fn check(names: &[&str]) {
        let index = SimilarNames::new(names.iter().copied());
        for name in names.iter().copied().chain(["zzz", "Übung", "f"]) {
            let expected = corrections(name, names).into_iter().next();
            assert_eq!(index.find(name), expected.as_deref(), "{name}");
        }
    }

    #[test]
    fn the_index_finds_the_same_name_as_a_comparison_with_every_name() {
        let numbered: Vec<String> = (0..700).map(|i| format!("a{i}")).collect();
        check(&numbered.iter().map(String::as_str).collect::<Vec<_>>());
        let mut state = 7_u64;
        let mut words = std::collections::BTreeSet::new();
        for letters in ["ab", "abcdeA", "abcdefghijklmnopqrstuvwxyz_", "äöüÄB1"] {
            for _ in 0..250 {
                let mut word = String::new();
                for _ in 0..=state % 11 {
                    state = state
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1);
                    let at = usize::try_from(state >> 33).unwrap() % letters.chars().count();
                    word.extend(letters.chars().nth(at));
                }
                words.insert(word);
            }
        }
        check(&words.iter().map(String::as_str).collect::<Vec<_>>());
        check(&[
            "user",
            "users",
            "user_name",
            "username",
            "usr",
            "resu",
            "User",
        ]);
    }
}
