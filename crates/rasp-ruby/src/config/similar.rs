use std::cmp::Ordering;

pub(crate) fn corrections(input: &str, dictionary: &[&str]) -> Vec<String> {
    let normalized = normalize(input);
    let length = normalized.len();
    let threshold = if length > 3 { 0.834 } else { 0.77 };
    let mut words: Vec<(f64, &str)> = dictionary
        .iter()
        .filter(|word| **word != input && jaro_winkler(&normalize(word), &normalized) >= threshold)
        .map(|word| (jaro_winkler(&chars(word), &normalized), *word))
        .collect();
    words.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(Ordering::Equal));
    words.reverse();
    let near: Vec<String> = words
        .iter()
        .filter(|(_, word)| levenshtein(&normalize(word), &normalized) <= length.div_ceil(4))
        .map(|(_, word)| (*word).to_owned())
        .collect();
    if !near.is_empty() {
        return near;
    }
    words
        .iter()
        .find(|(_, word)| {
            let word = normalize(word);
            levenshtein(&word, &normalized) < length.min(word.len())
        })
        .map(|(_, word)| (*word).to_owned())
        .into_iter()
        .collect()
}

fn chars(text: &str) -> Vec<char> {
    text.chars().collect()
}

fn normalize(text: &str) -> Vec<char> {
    text.to_lowercase().chars().filter(|c| *c != '@').collect()
}

fn jaro(a: &[char], b: &[char]) -> f64 {
    let (a, b) = if a.len() > b.len() { (b, a) } else { (a, b) };
    let range = (b.len() / 2).saturating_sub(1);
    let mut used_a = vec![false; a.len()];
    let mut used_b = vec![false; b.len()];
    let mut common = 0.0;
    for (i, c) in a.iter().enumerate() {
        let window = i.saturating_sub(range)..(i + range + 1).min(b.len());
        if let Some(j) = window.into_iter().find(|&j| !used_b[j] && b[j] == *c) {
            used_a[i] = true;
            used_b[j] = true;
            common += 1.0;
        }
    }
    if common == 0.0 {
        return 0.0;
    }
    let left = a
        .iter()
        .zip(&used_a)
        .filter(|(_, used)| **used)
        .map(|(c, _)| c);
    let right = b
        .iter()
        .zip(&used_b)
        .filter(|(_, used)| **used)
        .map(|(c, _)| c);
    let swaps = (left.zip(right).filter(|(a, b)| a != b).count() / 2) as f64;
    (common / a.len() as f64 + common / b.len() as f64 + (common - swaps) / common) / 3.0
}

fn jaro_winkler(a: &[char], b: &[char]) -> f64 {
    let distance = jaro(a, b);
    if distance > 0.7 {
        let prefix = a.iter().zip(b).take(4).take_while(|(a, b)| a == b).count();
        distance + prefix as f64 * 0.1 * (1.0 - distance)
    } else {
        distance
    }
}

pub(crate) fn levenshtein(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, c) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, d) in b.iter().enumerate() {
            let next = (diagonal + usize::from(c != d))
                .min(row[j] + 1)
                .min(row[j + 1] + 1);
            diagonal = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}
