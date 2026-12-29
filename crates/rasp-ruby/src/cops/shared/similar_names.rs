use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::mem;

use crate::config::similar::levenshtein;

const PREFIX: usize = 4;
const PLACES: usize = 32;
const LETTERS: usize = 64;
const FEW: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Shape {
    length: usize,
    written: usize,
    kept: usize,
    letters: usize,
}

#[derive(Debug)]
struct Word<'a> {
    text: &'a str,
    order: usize,
    chars: Vec<char>,
    letters: u128,
}

#[derive(Debug)]
struct Group<'a> {
    shape: Shape,
    words: Vec<Word<'a>>,
    blocks: usize,
    bits: Vec<u64>,
    sizes: Vec<usize>,
}

#[derive(Debug)]
pub struct SimilarNames<'a> {
    groups: Vec<Group<'a>>,
}

struct Query<'q> {
    input: &'q str,
    chars: Vec<char>,
    letters: u128,
    places: Vec<usize>,
    threshold: f64,
    distance: usize,
}

type Found<'a> = Option<(f64, usize, &'a str)>;

#[derive(Default)]
struct Best<'a> {
    near: Found<'a>,
    far: Found<'a>,
}

#[derive(Clone, Copy)]
struct Limit {
    common: usize,
    swaps: usize,
    shared: usize,
}

#[derive(Clone, Copy)]
struct Reach {
    score: Option<f64>,
    is_near: bool,
    is_far: bool,
}

struct Counts {
    always: usize,
    digits: Vec<Vec<u64>>,
    blocks: usize,
}

impl Counts {
    fn new(blocks: usize, always: usize, rows: impl Iterator<Item = Vec<u64>>) -> Self {
        let mut digits: Vec<Vec<u64>> = Vec::new();
        for (before, mut carry) in rows.enumerate() {
            if (before + 1).is_power_of_two() {
                digits.push(vec![0; blocks]);
            }
            for digit in &mut digits {
                for (digit, carry) in digit.iter_mut().zip(&mut carry) {
                    (*digit, *carry) = (*digit ^ *carry, *digit & *carry);
                }
            }
        }
        Self {
            always,
            digits,
            blocks,
        }
    }

    fn at_least(&self, wanted: usize) -> Vec<u64> {
        let Some(wanted) = wanted.checked_sub(self.always) else {
            return vec![u64::MAX; self.blocks];
        };
        let mut more = vec![0; self.blocks];
        if wanted >> self.digits.len() > 0 {
            return more;
        }
        let mut same = vec![u64::MAX; self.blocks];
        for (place, digit) in self.digits.iter().enumerate().rev() {
            let is_set = wanted >> place & 1 == 1;
            for ((more, same), digit) in more.iter_mut().zip(&mut same).zip(digit) {
                if !is_set {
                    *more |= *same & digit;
                }
                *same &= if is_set { *digit } else { !digit };
            }
        }
        more.iter().zip(&same).map(|(a, b)| a | b).collect()
    }
}

#[derive(Default)]
struct Places {
    in_place: OnceCell<[Vec<u64>; 2]>,
    nearby: OnceCell<Counts>,
}

impl<'a> SimilarNames<'a> {
    #[must_use]
    pub fn new(names: impl IntoIterator<Item = &'a str>) -> Self {
        let mut groups: BTreeMap<Shape, Vec<Word<'a>>> = BTreeMap::new();
        for (order, text) in names.into_iter().enumerate() {
            let chars = normalize(text);
            let is_kept = |c: &char| *c != '@' && c.to_lowercase().eq([*c]);
            let kept: Vec<char> = text.chars().filter(is_kept).collect();
            let letters = letters(&kept);
            let shape = Shape {
                length: chars.len(),
                written: text.chars().count(),
                kept: kept.len(),
                letters: letters.count_ones() as usize,
            };
            groups.entry(shape).or_default().push(Word {
                text,
                order,
                chars,
                letters,
            });
        }
        let groups = groups.into_iter();
        Self {
            groups: groups
                .map(|(shape, words)| Group::new(shape, words))
                .collect(),
        }
    }

    #[must_use]
    pub fn find(&self, input: &str) -> Option<&'a str> {
        let chars = normalize(input);
        let query = Query {
            input,
            letters: letters(&chars),
            places: places(&chars).collect(),
            threshold: if chars.len() > 3 { 0.834 } else { 0.77 },
            distance: chars.len().div_ceil(4),
            chars,
        };
        let mut best = Best::default();
        let mut groups: Vec<_> = self.groups.iter().collect();
        groups.sort_by_key(|group| group.shape.length.abs_diff(query.chars.len()));
        for group in groups {
            group.search(&query, &mut best);
        }
        best.near.or(best.far).map(|(_, _, name)| name)
    }
}

impl<'a> Group<'a> {
    fn new(shape: Shape, words: Vec<Word<'a>>) -> Self {
        let mut group = Self {
            shape,
            blocks: words.len().div_ceil(64),
            words,
            bits: Vec::new(),
            sizes: Vec::new(),
        };
        if group.words.len() > FEW {
            group.add_rows();
        }
        group
    }

    fn add_rows(&mut self) {
        self.sizes = vec![0; LETTERS * (2 + self.shape.length.min(PLACES))];
        self.bits = vec![0; self.sizes.len() * self.blocks];
        for (at, word) in self.words.iter().enumerate() {
            for row in letter_rows(word.letters).chain(places(&word.chars)) {
                self.bits[row * self.blocks + at / 64] |= 1 << (at % 64);
                self.sizes[row] += 1;
            }
        }
    }

    fn row(&self, row: usize) -> &[u64] {
        &self.bits[row * self.blocks..][..self.blocks]
    }

    fn search(&self, query: &Query<'_>, best: &mut Best<'a>) {
        let (own, shape) = (query.chars.len(), self.shape);
        let letters = query.letters.count_ones() as usize;
        let unseen = (own - letters).min(shape.kept - shape.letters);
        let most = letters.min(shape.letters) + unseen;
        let last = self.words[self.words.len() - 1].order;
        let is_whole = |common| common == own && common == shape.written;
        let can_improve = |common, shared, last, best: &Best<'a>| {
            let is_reordered = is_whole(common) && shared < own.min(PREFIX);
            let limit = Limit {
                common,
                swaps: usize::from(is_reordered),
                shared,
            };
            self.reach(query, limit).can_improve(last, best)
        };
        if !can_improve(most, PREFIX, last, best) {
            return;
        }
        if self.words.len() <= FEW {
            for word in self.words.iter().rev() {
                let common = (word.letters & query.letters).count_ones() as usize + unseen;
                let shared = shared_start(&word.chars, &query.chars);
                if can_improve(common, shared, word.order, best) {
                    self.score(query, word, best);
                }
            }
            return;
        }
        let same_letters = self.count(&letter_rows(query.letters).collect::<Vec<_>>());
        let mut with_common = vec![Vec::new(); most + 1];
        let places = Places::default();
        let starts = self.shared_starts(query);
        for (shared, mut left) in starts.into_iter().enumerate().rev() {
            for common in (unseen..=most).rev() {
                if is_empty(&left) || !can_improve(common, shared, last, best) {
                    break;
                }
                if with_common[common].is_empty() {
                    with_common[common] = same_letters.at_least(common - unseen);
                }
                let mut words = take(&mut left, &with_common[common]);
                if is_empty(&words) {
                    continue;
                }
                let mut visit = |words, common, swaps| {
                    let limit = Limit {
                        common,
                        swaps,
                        shared,
                    };
                    self.visit(query, &places, words, limit, best);
                };
                if is_whole(common) {
                    let in_place = places.in_place.get_or_init(|| self.in_place(query));
                    let [unmoved, few_moved] = in_place;
                    visit(take(&mut words, unmoved), own, 0);
                    visit(take(&mut words, few_moved), own, 1);
                    visit(words, own, 2);
                } else {
                    visit(words, common, 0);
                }
            }
        }
    }

    fn count(&self, rows: &[usize]) -> Counts {
        let is_always = |row: &&usize| self.sizes[**row] == self.words.len();
        let always = rows.iter().filter(is_always).count();
        let sometimes = rows
            .iter()
            .filter(|row| self.sizes[**row] > 0 && !is_always(row));
        let sometimes = sometimes.map(|&row| self.row(row).to_vec());
        Counts::new(self.blocks, always, sometimes)
    }

    fn visit(
        &self,
        query: &Query<'_>,
        places: &Places,
        mut words: Vec<u64>,
        limit: Limit,
        best: &mut Best<'a>,
    ) {
        let last = self.words[self.words.len() - 1].order;
        let reach = self.reach(query, limit);
        if !reach.can_improve(last, best) {
            return;
        }
        let shape = self.shape;
        let count: usize = words.iter().map(|words| words.count_ones() as usize).sum();
        if count <= 8 * self.blocks || shape.kept < shape.written || shape.length > PLACES {
            self.score_all(query, &words, reach, best);
            return;
        }
        let nearby = places.nearby.get_or_init(|| self.nearby(query));
        for common in (0..=limit.common).rev() {
            let swaps = if common == limit.common {
                limit.swaps
            } else {
                0
            };
            let nearer = Limit {
                common,
                swaps,
                ..limit
            };
            let reach = self.reach(query, nearer);
            if !reach.can_improve(last, best) {
                break;
            }
            let words = take(&mut words, &nearby.at_least(common));
            self.score_all(query, &words, reach, best);
        }
    }

    fn shared_starts(&self, query: &Query<'_>) -> [Vec<u64>; PREFIX + 1] {
        let mut starts = [const { Vec::new() }; PREFIX + 1];
        let mut words = vec![u64::MAX; self.blocks];
        words[self.blocks - 1] >>= self.blocks * 64 - self.words.len();
        let rows = query.places.iter().take(PREFIX.min(self.shape.length));
        let mut shared = 0;
        for &row in rows {
            let nearer = take(&mut words, self.row(row));
            starts[shared] = mem::replace(&mut words, nearer);
            shared += 1;
        }
        starts[shared] = words;
        starts
    }

    fn in_place(&self, query: &Query<'_>) -> [Vec<u64>; 2] {
        let in_place = self.count(&query.places);
        let all = query.places.len();
        [all, all.saturating_sub(3)].map(|same| in_place.at_least(same))
    }

    fn nearby(&self, query: &Query<'_>) -> Counts {
        let rows = self.shape.length.min(PLACES);
        let range = (query.chars.len().max(self.shape.length) / 2).saturating_sub(1);
        let nearby = query.chars.iter().enumerate().map(|(place, &c)| {
            let mut nearby = vec![0; self.blocks];
            for place in place.saturating_sub(range)..(place + range + 1).min(rows) {
                let row = self.row(LETTERS * (2 + place) + letter(c));
                for (nearby, words) in nearby.iter_mut().zip(row) {
                    *nearby |= words;
                }
            }
            nearby
        });
        Counts::new(self.blocks, 0, nearby)
    }

    fn reach(&self, query: &Query<'_>, limit: Limit) -> Reach {
        let Limit {
            common,
            swaps,
            shared,
        } = limit;
        let own = query.chars.len();
        let shape = self.shape;
        let highest = |length, common, swaps| {
            let mut score = similarity(own, length, common, swaps);
            if swaps > 1 {
                score = score.max(similarity(own, length, common - 1, 0));
            }
            with_prefix_bonus(score, shared)
        };
        let lowered = (common + shape.length - shape.kept)
            .min(own)
            .min(shape.length);
        let distance = own.max(shape.length) - lowered;
        let is_similar = highest(shape.length, lowered, swaps) >= query.threshold;
        Reach {
            score: is_similar.then(|| highest(shape.written, common, swaps)),
            is_near: distance <= query.distance,
            is_far: distance < own.min(shape.length),
        }
    }

    fn score_all(&self, query: &Query<'_>, words: &[u64], reach: Reach, best: &mut Best<'a>) {
        for (block, &words) in words.iter().enumerate().rev() {
            let mut words = words;
            while words != 0 {
                let at = 63 - words.leading_zeros() as usize;
                words &= !(1 << at);
                let word = &self.words[block * 64 + at];
                if !reach.can_improve(word.order, best) {
                    return;
                }
                self.score(query, word, best);
            }
        }
    }

    fn score(&self, query: &Query<'_>, word: &Word<'a>, best: &mut Best<'a>) {
        if word.text == query.input {
            return;
        }
        let is_changed = self.shape.kept < self.shape.written;
        let score = if is_changed {
            jaro_winkler(&word.text.chars().collect::<Vec<_>>(), &query.chars)
        } else {
            jaro_winkler(&word.chars, &query.chars)
        };
        if !improves(best.near, score, word.order) {
            return;
        }
        let normal = if is_changed {
            jaro_winkler(&word.chars, &query.chars)
        } else {
            score
        };
        if normal < query.threshold {
            return;
        }
        let distance = levenshtein(&word.chars, &query.chars);
        let found = if distance <= query.distance {
            &mut best.near
        } else if distance < query.chars.len().min(word.chars.len()) {
            &mut best.far
        } else {
            return;
        };
        if improves(*found, score, word.order) {
            *found = Some((score, word.order, word.text));
        }
    }
}

impl Reach {
    fn can_improve(self, order: usize, best: &Best<'_>) -> bool {
        self.score.is_some_and(|score| {
            (self.is_near && improves(best.near, score, order))
                || (self.is_far && best.near.is_none() && improves(best.far, score, order))
        })
    }
}

fn take(words: &mut [u64], wanted: &[u64]) -> Vec<u64> {
    let blocks = words.iter_mut().zip(wanted);
    let taken = blocks.map(|(words, wanted)| {
        let taken = *words & wanted;
        *words &= !wanted;
        taken
    });
    taken.collect()
}

fn is_empty(words: &[u64]) -> bool {
    words.iter().all(|&words| words == 0)
}

fn improves(found: Found<'_>, score: f64, order: usize) -> bool {
    found.is_none_or(|found| (found.0, found.1) < (score, order))
}

fn letters(chars: &[char]) -> u128 {
    chars.iter().fold(0, |letters, &c| {
        let once = 1 << letter(c);
        letters
            | if letters & once == 0 {
                once
            } else {
                once << LETTERS
            }
    })
}

fn letter_rows(letters: u128) -> impl Iterator<Item = usize> {
    (0..2 * LETTERS).filter(move |row| letters >> row & 1 == 1)
}

fn places(chars: &[char]) -> impl Iterator<Item = usize> {
    let chars = chars.iter().take(PLACES).enumerate();
    chars.map(|(place, &c)| LETTERS * (2 + place) + letter(c))
}

fn letter(c: char) -> usize {
    c as usize % LETTERS
}

fn normalize(text: &str) -> Vec<char> {
    text.to_lowercase().chars().filter(|c| *c != '@').collect()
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
    with_prefix_bonus(jaro(a, b), shared_start(a, b))
}

fn shared_start(a: &[char], b: &[char]) -> usize {
    let start = a.iter().zip(b).take(PREFIX);
    start.take_while(|(a, b)| a == b).count()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::SimilarNames;
    use crate::config::similar::corrections;

    struct Random(u64);

    impl Random {
        fn below(&mut self, limit: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            usize::try_from(self.0 >> 33).unwrap() % limit
        }

        fn word(&mut self, letters: &str, longest: usize) -> String {
            let letters: Vec<char> = letters.chars().collect();
            let length = 1 + self.below(longest);
            (0..length)
                .map(|_| letters[self.below(letters.len())])
                .collect()
        }

        fn words(&mut self, letters: &str, longest: usize, count: usize) -> Vec<String> {
            let words: BTreeSet<_> = (0..count).map(|_| self.word(letters, longest)).collect();
            let mut words: Vec<_> = words.into_iter().collect();
            self.shuffle(&mut words);
            words
        }

        fn shuffle<T>(&mut self, items: &mut [T]) {
            for last in (1..items.len()).rev() {
                items.swap(last, self.below(last + 1));
            }
        }
    }

    fn check_some<T: AsRef<str>>(names: &[T], step: usize) {
        let names: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
        let index = SimilarNames::new(names.iter().copied());
        let others = ["zzz", "Übung", "f", "", "@", "Value12", "value_1"];
        for name in names.iter().copied().step_by(step).chain(others) {
            let expected = corrections(name, &names).into_iter().next();
            assert_eq!(index.find(name), expected.as_deref(), "{name}");
        }
    }

    fn check<T: AsRef<str>>(names: &[T]) {
        check_some(names, 1);
    }

    #[test]
    fn the_index_finds_the_same_name_as_a_comparison_with_every_name() {
        let numbered: Vec<String> = (0..700).map(|i| format!("a{i}")).collect();
        check(&numbered);
        let mut random = Random(7);
        let mut words = BTreeSet::new();
        for letters in ["ab", "abcdeA", "abcdefghijklmnopqrstuvwxyz_", "äöüÄB1"] {
            words.extend(random.words(letters, 11, 250));
        }
        check(&words.into_iter().collect::<Vec<_>>());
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

    #[test]
    fn names_with_the_same_start_and_digits_get_the_same_answer() {
        let numbered: Vec<String> = (0..4000).map(|i| format!("value{i}")).collect();
        check_some(&numbered, 97);
        let mut mixed: Vec<String> = (0..300)
            .map(|i| format!("item_{}_{}", ["a", "b", "A"][i % 3], i / 3))
            .chain((0..200).map(|i| format!("n{i}{i}_{}{}", i % 7, i % 7)))
            .chain((0..200).map(|i| format!("valueName{i}")))
            .collect();
        check(&mixed);
        Random(3).shuffle(&mut mixed);
        check(&mixed);
    }

    #[test]
    fn random_names_get_the_same_answer() {
        let mut random = Random(11);
        for (letters, longest) in [
            ("abcdefghijklmnopqrstuvwxyz", 1),
            ("aAbBcC@_", 1),
            ("aAbBcC@_", 6),
            ("abcABC", 12),
            ("0123456789", 5),
            ("abcdefghijklmnopqrstuvwxyz", 12),
            ("aabbcde_", 45),
            ("İıſKΣσςßẞ", 6),
            ("äöüÄÖ日本語a", 7),
            ("a\u{e1}\u{121}!\u{4e21}", 7),
        ] {
            check(&random.words(letters, longest, 200));
        }
    }

    #[test]
    fn names_with_the_same_letters_get_the_same_answer() {
        let mut random = Random(5);
        for letters in ["abcdefgh", "aabbccdd", "abcdefghijkl", "abcA@B1"] {
            let mut letters: Vec<char> = letters.chars().collect();
            let mut words = BTreeSet::new();
            for _ in 0..300 {
                random.shuffle(&mut letters);
                words.insert(letters.iter().collect::<String>());
            }
            let mut words: Vec<_> = words.into_iter().collect();
            random.shuffle(&mut words);
            check(&words);
        }
    }

    #[test]
    fn two_swaps_and_a_changed_letter_are_compared_exactly() {
        let mut random = Random(5);
        for length in (5..25).cycle().take(1500) {
            let base: Vec<char> = ('a'..='z').take(length).collect();
            let mut words = vec![base.iter().collect::<String>()];
            for _ in 0..4 {
                let mut word = base.clone();
                if random.below(2) == 0 {
                    for _ in 0..2 {
                        let at = random.below(length - 1);
                        word.swap(at, at + 1);
                    }
                } else {
                    word[random.below(length)] = 'z';
                }
                words.push(word.into_iter().collect());
            }
            check(&words);
        }
    }

    #[test]
    fn a_letter_that_can_be_kept_is_not_changed_when_it_is_made_small_again() {
        for c in '\0'..=char::MAX {
            for small in c.to_lowercase() {
                assert!(small.to_lowercase().eq([small]), "{c:?}");
            }
        }
    }
}
