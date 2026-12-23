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

pub(super) fn uris(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut rest = text.trim_start_matches('\u{feff}');
    let mut goes_on = false;
    let mut depth = 0_usize;
    let mut starts = true;
    loop {
        rest = after_trivia(rest);
        if let Some((uri, after)) = string(rest) {
            match found.last_mut().filter(|_| goes_on) {
                Some(last) => last.push_str(&uri),
                None => found.push(uri),
            }
            (rest, goes_on) = (after, true);
            continue;
        }
        goes_on = false;
        let (name, after) = word(rest);
        if starts
            && !rest.starts_with('@')
            && !matches!(name, "part" | "library" | "import" | "export" | "augment")
        {
            return found;
        }
        if starts && let Some(annotation) = rest.strip_prefix('@') {
            rest = after_trivia(word(annotation).1);
            if rest.starts_with('(') {
                rest = self::after(rest, ')');
            }
            continue;
        }
        if !name.is_empty() {
            (rest, starts) = (after, false);
            continue;
        }
        let mut chars = rest.chars();
        let Some(next) = chars.next() else {
            return found;
        };
        rest = chars.as_str();
        depth = match next {
            '(' => depth + 1,
            ')' => depth.saturating_sub(1),
            _ => depth,
        };
        starts = next == ';' && depth == 0;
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
            ("var a = 'b';\nimport 'c.dart';", vec![]),
            (
                "// import 'no.dart';\n@A('no')\nlibrary a.b;\nimport 'a.dart'\n  if (dart.library.io) \"b.dart\" as c show D, E;\nexport '../' /* x */ r'f.dart';\npart of 'g.dart';\nvoid h() => print('i');",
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
