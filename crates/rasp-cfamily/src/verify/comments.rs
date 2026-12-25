use super::skip_blank;

const NOTES: [&str; 6] = ["NOLINT", "TODO", "FIXME", "XXX", "HACK", "NOTE"];

const MARK: char = '\u{1}';

pub fn name_parts(name: &str) -> Vec<&str> {
    name.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|part| !part.is_empty())
        .collect()
}

const UNNAMED: [&str; 3] = ["anonymous", "anon", "unnamed"];

fn is_plain(c: char) -> bool {
    matches!(c, '_' | ':') || c.is_alphanumeric()
}

fn label_words<'a>(comment: &'a str, known: &[&str]) -> Option<Vec<&'a str>> {
    let text = comment.strip_prefix("//").unwrap_or_else(|| {
        let text = comment.strip_prefix("/*").unwrap_or(comment);
        text.strip_suffix("*/").unwrap_or(text)
    });
    let text = text.trim().trim_start_matches(['!', ' ']);
    text.strip_suffix(['.', ';'])
        .unwrap_or(text)
        .split_whitespace()
        .enumerate()
        .map(|(index, word)| {
            let bare = [('(', ')'), ('<', '>'), ('{', '}')]
                .iter()
                .find_map(|&(open, close)| word.strip_prefix(open)?.strip_suffix(close))
                .filter(|bare| UNNAMED.contains(bare))
                .unwrap_or(word);
            if index > 0 && word.chars().all(|c| "[]".contains(c)) {
                return Some(word);
            }
            let is_from_the_name =
                names_only(word, known) && word.chars().all(|c| is_plain(c) || "()[],".contains(c));
            if is_from_the_name {
                return Some(word);
            }
            let is_name = bare.chars().all(is_plain);
            let name = bare.trim_matches(':');
            (is_name && !name.is_empty()).then_some(name)
        })
        .collect()
}

pub fn labels_only_a_namespace(comment: &str, macros: &[String], name: &[&str]) -> bool {
    if labels_a_macro(comment, macros) {
        return true;
    }
    let Some(words) = label_words(comment, name) else {
        return false;
    };
    let mut follows_keyword = false;
    let mut may_be_old_name = true;
    words.into_iter().all(|word| {
        let after_keyword = std::mem::take(&mut follows_keyword);
        if word.eq_ignore_ascii_case("namespace") || macros.iter().any(|name| name == word) {
            follows_keyword = true;
            return true;
        }
        let is_filler = ["end", "of"]
            .iter()
            .chain(&UNNAMED)
            .any(|filler| word.eq_ignore_ascii_case(filler));
        if is_filler || name_parts(word).iter().all(|part| name.contains(part)) {
            return true;
        }
        after_keyword
            && std::mem::take(&mut may_be_old_name)
            && !NOTES.iter().any(|note| word.starts_with(note))
    })
}

fn labels_a_macro(comment: &str, macros: &[String]) -> bool {
    let text = comment
        .trim_start_matches(['/', '*', ' '])
        .trim_end_matches(['/', '*', ' ', '.']);
    macros.iter().any(|name| {
        text.strip_prefix(name.as_str())
            .and_then(|rest| rest.strip_prefix('('))
            .and_then(|rest| rest.strip_suffix(')'))
            .is_some_and(|argument| {
                let is_quoted = argument.len() > 1
                    && argument.starts_with('"')
                    && argument.ends_with('"')
                    && argument.matches('"').count() == 2;
                is_quoted
                    || argument
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '_' | ':'))
            })
    })
}

pub fn names_only(comment: &str, name: &[&str]) -> bool {
    let parts = name_parts(comment);
    !parts.is_empty() && parts.iter().all(|part| name.contains(part))
}

fn line_prefix(comment: &str) -> &'static str {
    ["///<", "//!<", "///", "//!", "//:"]
        .into_iter()
        .find(|prefix| comment.starts_with(prefix))
        .unwrap_or("//")
}

fn push_words(out: &mut String, text: &str) {
    for word in text.split_whitespace().filter(|word| *word != "\\") {
        out.push_str(word);
        out.push(' ');
    }
}

pub fn push_comment(out: &mut String, raw: &str) {
    let raw = raw.get(skip_blank(raw, 0)..).unwrap_or(raw);
    let is_block = raw.starts_with("/*");
    let prefix = if is_block { "/*" } else { line_prefix(raw) };
    let last_prefix = out
        .rsplit_once(MARK)
        .and_then(|(_, rest)| rest.split(' ').next());
    if last_prefix != Some(prefix) {
        out.push(MARK);
        out.push_str(prefix);
        out.push(' ');
    }
    let text = raw.strip_prefix(prefix).unwrap_or(raw);
    if !is_block {
        for (index, line) in text.split('\n').enumerate() {
            let line = line.trim();
            let line = line.strip_suffix('\\').unwrap_or(line);
            let is_marked = index > 0 && line.starts_with("//");
            push_words(
                out,
                if is_marked {
                    line.trim_start_matches('/')
                } else {
                    line
                },
            );
        }
        return;
    }
    let text = text.strip_suffix("*/").unwrap_or(text);
    for line in text.split('\n') {
        let line = line.trim();
        let line = line.strip_suffix('\\').unwrap_or(line);
        for word in line.split_whitespace() {
            let text = word.trim_start_matches('*');
            let is_marked = word.len() - text.len() > 1;
            push_words(
                out,
                if is_marked && !text.is_empty() {
                    word
                } else {
                    text
                },
            );
        }
    }
}

pub fn append(out: &mut String, comment: &str) {
    let last_prefix = out
        .rsplit_once(MARK)
        .and_then(|(_, rest)| rest.split(' ').next());
    let prefix = comment
        .strip_prefix(MARK)
        .and_then(|rest| rest.split(' ').next());
    if last_prefix.is_some() && last_prefix == prefix {
        let words = comment.split_once(' ').map_or("", |(_, words)| words);
        out.push_str(words);
    } else {
        out.push_str(comment);
    }
}

pub fn sorted_words(comments: &str) -> String {
    let mut words: Vec<&str> = comments
        .split(' ')
        .filter(|word| !word.is_empty() && !word.starts_with(MARK))
        .collect();
    words.sort_unstable();
    words.join(" ")
}

pub fn shown(comments: &str) -> String {
    comments
        .split(' ')
        .filter(|word| !word.starts_with(MARK))
        .collect::<Vec<_>>()
        .join(" ")
        .trim_end()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::{labels_only_a_namespace, push_comment};

    #[test]
    fn a_label_holds_nothing_but_the_name() {
        let label = |comment| labels_only_a_namespace(comment, &["SUITE".to_owned()], &["a", "b"]);
        for comment in [
            "//",
            "// namespace",
            "// namespace a::b",
            "// namespace old",
            "// namespace old::name",
            "/* END OF namespace old */",
            "// end anonymous namespace",
            "// a::b",
            "// b",
            "// namespace (anonymous)",
            "// namespace <unnamed>",
            "// end namespace a;",
            "// !a",
            "//! namespace a",
            "// SUITE(old)",
            "// SUITE(\"an old name\").",
        ] {
            assert!(label(comment), "{comment}");
        }
        for comment in [
            "// TODO: split this file",
            "// NOLINT",
            "// namespace a NOLINT",
            "// namespace NOLINT",
            "// namespace a, see b.h",
            "// namespace is too large",
            "// old",
            "// }}}",
            "/* }}} */",
            "// @}",
            "//!< @}",
            "/** @} */",
            "// ---------",
            "// :-)",
            "// ::",
            "// \u{1f680}",
            "//////",
            "/// namespace a",
            "// namespace a }}}",
            "// namespace a <-- !!!",
            "// namespace a?",
            "// ends the größe part",
            "// SUITE(a) runs (twice)",
            "// SUITE(do not remove, see the list)",
        ] {
            assert!(!label(comment), "{comment}");
        }
    }

    #[test]
    fn reflowed_comments_hold_the_same_words() {
        let words = |comments: &[&str]| {
            let mut out = String::new();
            for comment in comments {
                push_comment(&mut out, comment);
            }
            out
        };
        assert_eq!(words(&["//a b", "// c"]), words(&["// a", "// b c"]));
        assert_eq!(words(&["/* a\n   b */"]), words(&["/* a\n * b\n */"]));
        assert_ne!(words(&["// a / b"]), words(&["// a b"]));
        assert_eq!(
            words(&["// a /b //c // d"]),
            words(&["// a", "// /b", "// //c //", "// d"])
        );
        assert_eq!(words(&["/// a", "////b"]), words(&["/// a /b"]));
        assert_ne!(words(&["// a /b"]), words(&["// a", "// b"]));
        assert_ne!(words(&["/// a"]), words(&["// a"]));
        assert_ne!(words(&["// a", "// b"]), words(&["// ab"]));
    }
}
