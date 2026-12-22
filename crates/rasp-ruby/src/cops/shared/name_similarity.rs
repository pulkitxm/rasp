fn normalize(name: &str) -> Vec<char> {
    name.to_lowercase().chars().filter(|&c| c != '@').collect()
}

#[expect(
    clippy::cast_precision_loss,
    reason = "names are far shorter than the exact range of f64"
)]
fn jaro_distance(first: &[char], second: &[char]) -> f64 {
    let (short, long) = if first.len() > second.len() {
        (second, first)
    } else {
        (first, second)
    };
    let range = (long.len() / 2).saturating_sub(1);
    let mut in_short = vec![false; short.len()];
    let mut in_long = vec![false; long.len()];
    for (i, c) in short.iter().enumerate() {
        let window = i.saturating_sub(range)..(i + range + 1).min(long.len());
        if let Some(j) = window.into_iter().find(|&j| !in_long[j] && long[j] == *c) {
            in_short[i] = true;
            in_long[j] = true;
        }
    }
    let matched = |chars: &[char], flags: &[bool]| -> Vec<char> {
        let pairs = chars.iter().zip(flags);
        pairs.filter(|(_, flag)| **flag).map(|(c, _)| *c).collect()
    };
    let (left, right) = (matched(short, &in_short), matched(long, &in_long));
    if left.is_empty() {
        return 0.0;
    }
    let moved = left.iter().zip(&right).filter(|(a, b)| a != b).count() / 2;
    let count = left.len() as f64;
    (count / short.len() as f64 + count / long.len() as f64 + (count - moved as f64) / count) / 3.0
}

fn jaro_winkler_distance(first: &[char], second: &[char]) -> f64 {
    let distance = jaro_distance(first, second);
    if distance <= 0.7 {
        return distance;
    }
    let mut bonus = 0.0;
    for _ in first.iter().zip(second).take(4).take_while(|(a, b)| a == b) {
        bonus += 1.0;
    }
    distance + bonus * 0.1 * (1.0 - distance)
}

fn levenshtein_distance(first: &[char], second: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=second.len()).collect();
    for (i, a) in first.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, b) in second.iter().enumerate() {
            let cost = diagonal + usize::from(a != b);
            diagonal = row[j + 1];
            row[j + 1] = cost.min(diagonal + 1).min(row[j] + 1);
        }
    }
    row[second.len()]
}

#[must_use]
pub fn find_similar_name<'n>(
    target: &str,
    names: impl IntoIterator<Item = &'n str>,
) -> Option<&'n str> {
    let input = normalize(target);
    let threshold = if input.len() > 3 { 0.834 } else { 0.77 };
    let mut words: Vec<(f64, &str)> = names
        .into_iter()
        .filter(|&name| {
            name != target && jaro_winkler_distance(&normalize(name), &input) >= threshold
        })
        .map(|name| {
            let chars: Vec<char> = name.chars().collect();
            (jaro_winkler_distance(&chars, &input), name)
        })
        .collect();
    words.sort_by(|a, b| a.0.total_cmp(&b.0));
    words.reverse();
    let is_within = |name: &str, limit: usize| {
        let word = normalize(name);
        levenshtein_distance(&word, &input) <= limit
    };
    let is_shorter_than_name = |name: &str| {
        let word = normalize(name);
        levenshtein_distance(&word, &input) < word.len().min(input.len())
    };
    let limit = input.len().div_ceil(4);
    let mut found = words.iter().map(|(_, name)| *name);
    found
        .clone()
        .find(|name| is_within(name, limit))
        .or_else(|| found.find(|name| is_shorter_than_name(name)))
}
