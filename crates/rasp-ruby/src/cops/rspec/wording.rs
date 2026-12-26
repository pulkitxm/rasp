use crate::config::Map;
use crate::ruby_regex::Regexp;

crate::regexes! {
    SHOULD_NOT = r"\Ashould(?:n't|n’t| not)\b", "i";
    SHOULD_NOT_BE = r"\Ashould(?:n't|n’t| not)\b be\b", "i";
    WILL_NOT = r"\Awill not\b", "i";
    WONT = r"\Awo(?:n't|n’t)\b", "i";
    TAKES_ES = r"(?:o|s|x|ch|sh|z)\z", "i";
    TAKES_IES = r"[^aeou]y\z", "i";
}

fn is_upper_case(word: &str) -> bool {
    word.to_uppercase() == word
}

fn with_suffix(word: &str, suffix: &str) -> String {
    if is_upper_case(word) {
        format!("{word}{}", suffix.to_uppercase())
    } else {
        format!("{word}{suffix}")
    }
}

fn replace_prefix(text: &str, prefix: &Regexp, replacement: &str) -> Option<String> {
    let found = prefix.find(text)?;
    let replacement = if is_upper_case(found.as_str()) {
        replacement.to_uppercase()
    } else {
        replacement.to_owned()
    };
    Some(replacement + &text[found.end()..])
}

fn third_person(word: &str, replacements: Option<&Map>) -> String {
    if let Some(replacement) = replacements.and_then(|own| own.get(word)) {
        return replacement.to_string();
    }
    if TAKES_ES.is_match(word) {
        return with_suffix(word, "es");
    }
    match word.strip_suffix(['y', 'Y']) {
        Some(stem) if TAKES_IES.is_match(word) => with_suffix(stem, "ies"),
        _ => with_suffix(word, "s"),
    }
}

#[must_use]
pub fn in_present_tense(text: &str, ignored: &[String], replacements: Option<&Map>) -> String {
    let negations = [
        (&SHOULD_NOT_BE, "is not"),
        (&SHOULD_NOT, "does not"),
        (&WILL_NOT, "does not"),
        (&WONT, "does not"),
    ];
    let negated = negations
        .iter()
        .find_map(|(prefix, replacement)| replace_prefix(text, prefix, replacement));
    if let Some(negated) = negated {
        return negated;
    }
    let is_ignored = |word: &str| {
        ignored
            .iter()
            .any(|ignored| ignored.eq_ignore_ascii_case(word))
    };
    let mut words: Vec<_> = text
        .split_ascii_whitespace()
        .skip(1)
        .map(str::to_owned)
        .collect();
    if let Some(verb) = words.iter_mut().find(|word| !is_ignored(word)) {
        *verb = third_person(verb, replacements);
    }
    words.join(" ")
}
