use std::path::Path;

const SLASHES: [&str; 10] = [
    "cjs", "cts", "js", "json", "json5", "jsonc", "mjs", "mts", "ts", "tsx",
];
const SEMICOLONS: [&str; 3] = [".flake8", "cfg", "ini"];
const TRIPLES: [&str; 2] = ["\"\"\"", "'''"];

pub(super) fn count(path: &Path, text: &str) -> usize {
    let name = path.file_name().and_then(|name| name.to_str());
    let extension = path.extension().and_then(|extension| extension.to_str());
    let is_one_of = |known: &[&str]| {
        [name, extension]
            .into_iter()
            .flatten()
            .any(|it| known.contains(&it))
    };
    let start = text.trim_start();
    if is_one_of(&SLASHES) || ["{", "//", "/*"].iter().any(|it| start.starts_with(it)) {
        return of_slashes(text);
    }
    if name.is_some_and(|name| name.ends_with("ignore")) {
        return at_line_starts(text, &["#"]);
    }
    if is_one_of(&SEMICOLONS) {
        return at_line_starts(text, &["#", ";"]);
    }
    of_hashes(text)
}

fn at_line_starts(text: &str, marks: &[&str]) -> usize {
    text.lines()
        .map(str::trim_start)
        .filter(|line| marks.iter().any(|mark| line.starts_with(mark)))
        .count()
}

fn of_slashes(text: &str) -> usize {
    let mut count = 0;
    let mut rest = text;
    while let Some(at) = rest.find(['"', '\'', '`', '/']) {
        let found = rest.get(at..).unwrap_or_default();
        let end = if found.starts_with("//") {
            count += 1;
            found.find('\n')
        } else if let Some(inside) = found.strip_prefix("/*") {
            count += 1;
            inside.find("*/").map(|end| end + 4)
        } else if found.starts_with('/') {
            Some(1)
        } else {
            Some(text_end(found))
        };
        rest = end.and_then(|end| found.get(end..)).unwrap_or_default();
    }
    count
}

fn of_hashes(text: &str) -> usize {
    let mut count = 0;
    let mut rest = text;
    let mut before = '\n';
    while let Some(at) = rest.find(['"', '\'', '#']) {
        let (passed, found) = rest.split_at(at);
        before = passed.chars().next_back().unwrap_or(before);
        let quotes = TRIPLES.iter().find(|it| found.starts_with(**it));
        let end = match (quotes, found.starts_with('#')) {
            (Some(quotes), _) => {
                let inside = found.get(3..).unwrap_or_default();
                inside.find(quotes).map(|end| end + 6)
            }
            (None, false) if before.is_alphanumeric() => Some(1),
            (None, false) => Some(text_end(found)),
            (None, true) if before.is_whitespace() => {
                count += 1;
                found.find('\n')
            }
            (None, true) => Some(1),
        };
        before = ' ';
        rest = end.and_then(|end| found.get(end..)).unwrap_or_default();
    }
    count
}

fn text_end(found: &str) -> usize {
    let quote = found.chars().next();
    let mut is_escaped = false;
    for (at, letter) in found.char_indices().skip(1) {
        if is_escaped {
            is_escaped = false;
        } else if letter == '\\' && quote != Some('\'') {
            is_escaped = true;
        } else if Some(letter) == quote || (letter == '\n' && quote != Some('`')) {
            return at + letter.len_utf8();
        }
    }
    found.len()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::count;

    #[test]
    fn counts_the_comments_of_each_syntax() {
        for (name, text, expected) in [
            (
                "knip.json",
                "{ // one\n  \"a\": \"https://b/*c*/\", /* two\n */ \"d\": 1 // three\n}",
                3,
            ),
            (".prettierrc", "{\n  // one\n  \"semi\": false\n}\n", 1),
            (".prettierrc", "# one\nsemi: false # two\nparser: a#b\n", 2),
            (
                "typos.toml",
                "a = '#b'\nc = \"#\\\"#\" # one\nd = '''\n# no\n'''\n",
                1,
            ),
            (".yml", "title: don't # one\nother: 'it' # two\n", 2),
            (
                ".flake8",
                "[flake8]\n; one\nignore =\n    # two\n    E203\n",
                2,
            ),
            (".prettierignore", "# one\nmade/ #no\n", 1),
            (
                "knip.ts",
                "const a = 'it'; // one\nexport default { a };\n",
                1,
            ),
            ("empty.toml", "", 0),
        ] {
            assert_eq!(count(Path::new(name), text), expected, "{name}: {text}");
        }
    }
}
