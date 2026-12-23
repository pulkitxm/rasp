use std::sync::LazyLock;

use regex::Regex;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Directive {
    Part(String),
    PartOfUri(String),
    PartOf,
    Other,
}

fn after_trivia(mut text: &str) -> &str {
    loop {
        text = text.trim_start();
        if text.starts_with("//") || text.starts_with("#!") {
            text = text.split_once(['\n', '\r']).map_or("", |(_, rest)| rest);
        } else if text.starts_with("/*") {
            text = after_block_comment(text);
        } else {
            return text;
        }
    }
}

fn after_block_comment(text: &str) -> &str {
    let mut depth = 0_usize;
    let mut rest = text;
    loop {
        if let Some(inner) = rest.strip_prefix("/*") {
            depth += 1;
            rest = inner;
        } else if let Some(outer) = rest.strip_prefix("*/") {
            depth -= 1;
            rest = outer;
            if depth == 0 {
                return rest;
            }
        } else {
            let mut chars = rest.chars();
            if chars.next().is_none() {
                return "";
            }
            rest = chars.as_str();
        }
    }
}

fn word(text: &str) -> (&str, &str) {
    let end = text
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '.')))
        .unwrap_or(text.len());
    text.split_at(end)
}

fn string(text: &str) -> Option<(String, &str)> {
    let quoted = text.strip_prefix('r').unwrap_or(text);
    let quote = ["'''", "\"\"\"", "'", "\""]
        .into_iter()
        .find(|quote| quoted.starts_with(quote))?;
    let inside = quoted.strip_prefix(quote)?;
    let is_raw = quoted.len() < text.len();
    let end = inside.match_indices(quote).map(|(at, _)| at).find(|at| {
        let before = inside.get(..*at).unwrap_or_default();
        let slashes = before.len() - before.trim_end_matches('\\').len();
        is_raw || slashes % 2 == 0
    })?;
    let rest = inside.get(end + quote.len()..)?;
    Some((inside.get(..end)?.to_owned(), rest))
}

fn after(text: &str, close: char) -> &str {
    let mut rest = text;
    let mut depth = 0_usize;
    loop {
        rest = after_trivia(rest);
        if let Some((_, after)) = string(rest) {
            rest = after;
            continue;
        }
        let mut chars = rest.chars();
        let Some(next) = chars.next() else {
            return "";
        };
        rest = chars.as_str();
        depth = match next {
            '(' => depth + 1,
            ')' => depth.saturating_sub(1),
            _ => depth,
        };
        if next == close && depth == 0 {
            return rest;
        }
    }
}

fn part(text: &str) -> Directive {
    let text = after_trivia(text);
    if let Some((uri, _)) = string(text) {
        return Directive::Part(uri);
    }
    let ("of", rest) = word(text) else {
        return Directive::Other;
    };
    let rest = after_trivia(rest);
    string(rest).map_or_else(|| Directive::PartOf, |(uri, _)| Directive::PartOfUri(uri))
}

pub(super) fn directives(text: &str) -> Vec<Directive> {
    let mut found = Vec::new();
    let mut rest = text.trim_start_matches('\u{feff}');
    loop {
        rest = after_trivia(rest);
        if let Some(annotation) = rest.strip_prefix('@') {
            rest = after_trivia(word(annotation).1);
            if rest.starts_with('(') {
                rest = after(rest, ')');
            }
            continue;
        }
        let (keyword, tail) = word(rest);
        match keyword {
            "part" => found.push(part(tail)),
            "library" | "import" | "export" | "augment" => found.push(Directive::Other),
            _ => return found,
        }
        rest = after(tail, ';');
    }
}

#[expect(
    clippy::expect_used,
    reason = "the pattern is a constant exercised by the tests"
)]
fn keywords() -> Regex {
    Regex::new(r"\b(?:import|export|part|library|docImport)\b").expect("keyword pattern compiles")
}

pub(super) fn uris(text: &str) -> Vec<String> {
    static KEYWORDS: LazyLock<Regex> = LazyLock::new(keywords);
    let mut found = Vec::new();
    for keyword in KEYWORDS.find_iter(text) {
        let tail = text.get(keyword.end()..).unwrap_or_default();
        if keyword.as_str() == "docImport" && string(tail.trim_start()).is_none() {
            found.push(String::new());
            continue;
        }
        let mut rest = after_trivia(tail);
        while let ("of" | "augment" | "library", after) = word(rest) {
            rest = after_trivia(after);
        }
        if string(rest).is_some() {
            strings_until_semicolon(rest, &mut found);
        }
    }
    found
}

fn strings_until_semicolon(text: &str, found: &mut Vec<String>) {
    let mut rest = text;
    let mut open: Option<String> = None;
    loop {
        rest = after_trivia(rest);
        if let Some((uri, after)) = string(rest) {
            open.get_or_insert_default().push_str(&uri);
            rest = after;
            continue;
        }
        found.extend(open.take());
        let mut chars = rest.chars();
        if matches!(chars.next(), None | Some(';')) {
            return;
        }
        rest = chars.as_str();
    }
}

#[cfg(test)]
mod tests {
    use super::Directive::{Other, Part, PartOf, PartOfUri};
    use super::{directives, uris};

    #[test]
    fn every_uri_of_the_directives_is_read() {
        for (text, expected) in [
            ("", vec![]),
            ("var a = 'b';\nimport 'c.dart';", vec!["c.dart"]),
            ("@A<int>()\nimport 'c.dart';", vec!["c.dart"]),
            (
                ";;@A . b ()\nexport 'c.dart'; void f() {}\npart 'd.dart';",
                vec!["c.dart", "d.dart"],
            ),
            ("/// @docImport 'a.dart';\nlibrary;", vec!["a.dart"]),
            ("/// @docImport\n/// 'a.dart';\nlibrary;", vec![""]),
            (
                "var part = 'b'; var parts = ['c']; final important = 'd';",
                vec![],
            ),
            (
                "import augment 'a.dart'; augment library 'b.dart';",
                vec!["a.dart", "b.dart"],
            ),
            (
                "@A('no')\nlibrary a.b;\nimport 'a.dart'\n  if (dart.library.io) \"b.dart\" as c show D, E;\nexport '../' /* x */ r'f.dart';\npart of 'g.dart';\nvoid h() => print('i');",
                vec!["a.dart", "b.dart", "../f.dart", "g.dart"],
            ),
            ("import 'a.dart'", vec!["a.dart"]),
        ] {
            assert_eq!(uris(text), expected, "{text}");
        }
    }

    #[test]
    fn directives_are_read_and_comments_and_code_are_not() {
        for (text, expected) in [
            ("", vec![]),
            ("void main() {}\npart of 'late.dart';\n", vec![]),
            (
                "// part of 'a.dart';\n/* part of b; /* c */ */ void f() {}\n",
                vec![],
            ),
            (
                "part of 'a.dart';\r\n",
                vec![PartOfUri("a.dart".to_owned())],
            ),
            ("\u{feff}part /* x */ of\n  a.b.c ;", vec![PartOf]),
            (
                "#!/usr/bin/env dart\n// c\n@Deprecated(\"a;)\")\nlibrary a;\nimport \"b.dart\" if (dart.library.io) 'c.dart' show D;\npart '''p.dart''';\n@pragma('x')\npart r'q.dart';\nclass A {}\npart 'no.dart';",
                vec![
                    Other,
                    Other,
                    Part("p.dart".to_owned()),
                    Part("q.dart".to_owned()),
                ],
            ),
            (
                "@Deprecated('Don\\'t; \\\\')\nlibrary a;\nimport r'\\';\npart 'p.dart';",
                vec![Other, Other, Part("p.dart".to_owned())],
            ),
            ("part", vec![Other]),
            ("import 'open", vec![Other]),
            ("/* open", vec![]),
            ("@a.b('é')part 'ü.dart';", vec![Part("ü.dart".to_owned())]),
        ] {
            assert_eq!(directives(text), expected, "{text}");
        }
    }
}
