use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;

use super::shell::{Command, assignment};

pub(super) const HERE: &str = "${RASP_HERE}";
pub(super) const BESIDE: &str = "${RASP_BESIDE}";
pub(super) const TEMPORARY: &str = "${RASP_TEMPORARY}";
pub(super) const ROOT: &str = "${RASP_ROOT}";

const QUIET: &str = r"\s*(?:&?>\s*/dev/null)?(?:\s*2>&1)?\s*";

fn form(text: &str) -> Option<Regex> {
    Regex::new(text).ok()
}

static FORMS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    let this = r#""?(?:\$0|\$\{0\}|\$BASH_SOURCE|\$\{BASH_SOURCE(?:\[0\])?(?::-\$0)?\})"?"#;
    let real = format!(
        r#"(?:{this}|"?\$\(\s*(?:realpath|readlink -f|readlink)\s+(?:--\s+)?{this}\s*\)"?)"#
    );
    let forms = [
        (
            r"\$\(\s*git rev-parse --show-toplevel\s*\)|`git rev-parse --show-toplevel`".to_owned(),
            ROOT,
        ),
        (
            r"\$\(\s*pwd(?:\s+-P)?\s*\)|`pwd`|\$\{PWD\}|\$PWD\b".to_owned(),
            HERE,
        ),
        (
            r"\$\(\s*mktemp\b[^()`]*\)|`mktemp\b[^`]*`".to_owned(),
            TEMPORARY,
        ),
        (
            format!(
                r"\$\(\s*dirname\s+(?:--\s+)?{real}\s*\)|`dirname\s+(?:--\s+)?{this}\s*`|\$\{{0%/\*\}}|\$\{{BASH_SOURCE(?:\[0\])?%/\*\}}"
            ),
            BESIDE,
        ),
        (
            format!(
                r#"\$\(\s*(?:CDPATH=\s*)?(?:builtin\s+)?cd\s+(?:-P\s+)?(?:--\s+)?"?([^"()&;`]*?)"?{QUIET}(?:&&|;)\s*pwd(?:\s+-P)?\s*\)"#
            ),
            "$1",
        ),
        (
            r#"\$\(\s*(?:realpath|readlink -f)\s+(?:--\s+)?"?([^"()&;`]*?)"?\s*\)"#.to_owned(),
            "$1",
        ),
        (
            r#"\$\(\s*dirname\s+(?:--\s+)?"?(\$\{RASP_[A-Z]+\})"?\s*\)"#.to_owned(),
            "$1/..",
        ),
    ];
    forms
        .into_iter()
        .filter_map(|(text, with)| Some((form(&text)?, with)))
        .collect()
});

pub(super) fn with_known_folders(script: &str) -> Cow<'_, str> {
    if !script.contains(['$', '`']) {
        return Cow::Borrowed(script);
    }
    let mut text = Cow::Borrowed(script);
    for _ in 0..3 {
        for (pattern, with) in &*FORMS {
            let with: Cow<'_, str> = if with.starts_with("${") {
                Cow::Owned(with.replace('$', "$$"))
            } else {
                Cow::Borrowed(with)
            };
            if pattern.is_match(&text) {
                text = Cow::Owned(pattern.replace_all(&text, with.as_ref()).into_owned());
            }
        }
    }
    text
}

pub(super) fn shown(text: &str) -> String {
    text.replace(HERE, "$PWD")
        .replace(BESIDE, "$(dirname \"$0\")")
        .replace(TEMPORARY, "$(mktemp)")
}

pub(super) type Values = BTreeMap<String, Vec<String>>;

const MOST_VALUES: usize = 40;

pub(super) fn values_in(commands: &[Command], known: &Values) -> Values {
    let mut all = known.clone();
    let mut add = |name: &str, value: &str| {
        let mentions_itself = first_known(value, &Values::from([(name.to_owned(), Vec::new())]))
            .is_some_and(|(_, found)| found.name == name);
        let value = if mentions_itself { "$" } else { value };
        let values = all.entry(name.to_owned()).or_default();
        if values.iter().all(|known| known != value) {
            values.push(value.to_owned());
        }
    };
    for command in commands {
        for (name, value) in &command.sets {
            add(name, value);
        }
        let Some((first, rest)) = command.words.split_first() else {
            continue;
        };
        match first.as_str() {
            "export" | "local" | "declare" | "readonly" | "typeset" => {
                for (name, value) in rest.iter().filter_map(|word| assignment(word)) {
                    add(name, value);
                }
            }
            "read" | "mapfile" | "readarray" | "getopts" | "printf" | "unset" | "let" => {
                for name in rest {
                    add(name, "$");
                }
            }
            "for" | "select" => {
                if let Some((name, items)) = rest.split_first() {
                    if items.len() < 2 {
                        add(name, "$");
                    }
                    for item in items.iter().skip(1) {
                        add(name, item);
                    }
                }
            }
            _ => {}
        }
    }
    all
}

struct Mention<'a> {
    before: &'a str,
    name: &'a str,
    default: Option<&'a str>,
    after: &'a str,
}

fn mention(text: &str) -> Option<Mention<'_>> {
    let mut from = 0;
    while let Some(found) = text.get(from..)?.find('$') {
        let at = from + found;
        let (before, rest) = text.split_at(at);
        let rest = rest.get(1..).unwrap_or_default();
        let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
        if let Some(inside) = rest.strip_prefix('{') {
            let end = inside.find(|c| !is_name(c)).unwrap_or(inside.len());
            let (name, tail) = inside.split_at(end);
            if let Some(after) = tail.strip_prefix('}').filter(|_| !name.is_empty()) {
                let default = None;
                return Some(Mention {
                    before,
                    name,
                    default,
                    after,
                });
            }
            let default = [":-", "-", ":="]
                .iter()
                .find_map(|sign| tail.strip_prefix(sign));
            if let Some((default, after)) = default.and_then(|rest| rest.split_once('}'))
                && !name.is_empty()
                && !default.contains('$')
            {
                return Some(Mention {
                    before,
                    name,
                    default: Some(default),
                    after,
                });
            }
        } else if rest.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            let end = rest.find(|c| !is_name(c)).unwrap_or(rest.len());
            let (name, after) = rest.split_at(end);
            let default = None;
            return Some(Mention {
                before,
                name,
                default,
                after,
            });
        }
        from = at + 1;
    }
    None
}

fn first_known<'a>(text: &'a str, values: &Values) -> Option<(usize, Mention<'a>)> {
    let mut from = 0;
    while let Some(found) = mention(text.get(from..)?) {
        let at = from + found.before.len();
        if values.contains_key(found.name) || found.default.is_some() {
            return Some((at, found));
        }
        from = text.len() - found.after.len();
    }
    None
}

pub(super) fn filled(words: &[String], values: &Values) -> Vec<Vec<String>> {
    let mut done = Vec::new();
    let mut open = vec![(words.to_vec(), 0_usize)];
    while let Some((words, depth)) = open.pop() {
        let next = words
            .iter()
            .enumerate()
            .find_map(|(at, word)| Some((at, first_known(word, values)?)));
        let Some((at, (start, found))) = next else {
            done.push(words);
            continue;
        };
        if depth > 12 || done.len() + open.len() > MOST_VALUES {
            return vec![vec!["$".to_owned()]];
        }
        let word = words.get(at).map_or("", String::as_str);
        let before = word.get(..start).unwrap_or_default();
        let mut options: Vec<&str> = values
            .get(found.name)
            .into_iter()
            .flatten()
            .map(String::as_str)
            .collect();
        options.extend(found.default);
        for value in options {
            let mut copy: Vec<String> = words.iter().take(at).cloned().collect();
            if before.is_empty() && found.after.is_empty() {
                copy.extend(value.split_whitespace().map(str::to_owned));
            } else {
                copy.push(format!("{before}{value}{}", found.after));
            }
            copy.extend(words.iter().skip(at + 1).cloned());
            open.push((copy, depth + 1));
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::{Values, filled, with_known_folders};

    #[test]
    fn folders_of_a_script_get_one_name() {
        for (script, wanted) in [
            ("bash $(pwd)/s.sh", "bash ${RASP_HERE}/s.sh"),
            ("$PWD/s.sh $PWDX", "${RASP_HERE}/s.sh $PWDX"),
            ("cd \"$(dirname \"$0\")/..\"", "cd \"${RASP_BESIDE}/..\""),
            (
                "D=\"$( cd -- \"$( dirname -- \"${BASH_SOURCE[0]}\" )\" &> /dev/null && pwd )\"",
                "D=\"${RASP_BESIDE}\"",
            ),
            (
                "D=\"$(cd \"$(dirname \"${BASH_SOURCE[0]}\")/..\" && pwd)\"",
                "D=\"${RASP_BESIDE}/..\"",
            ),
            ("D=$(dirname \"$(readlink -f \"$0\")\")", "D=${RASP_BESIDE}"),
            (
                "cd \"$(git rev-parse --show-toplevel)\"",
                "cd \"${RASP_ROOT}\"",
            ),
            ("T=$(mktemp -d)", "T=${RASP_TEMPORARY}"),
            ("D=${0%/*}", "D=${RASP_BESIDE}"),
            ("echo $(date)", "echo $(date)"),
        ] {
            assert_eq!(with_known_folders(script), wanted, "{script}");
        }
    }

    #[test]
    fn variables_take_every_value_they_are_given() {
        let values: Values = [
            ("A", vec!["x", "y z"]),
            ("B", vec!["$A/b"]),
            ("LOOP", vec!["$LOOP/x"]),
        ]
        .into_iter()
        .map(|(name, values)| {
            (
                name.to_owned(),
                values.into_iter().map(str::to_owned).collect(),
            )
        })
        .collect();
        let fill = |word: &str| {
            let mut all: Vec<String> = filled(&["run".to_owned(), word.to_owned()], &values)
                .iter()
                .map(|words| words.join("|"))
                .collect();
            all.sort();
            all
        };
        assert_eq!(fill("$A"), ["run|x", "run|y|z"]);
        assert_eq!(fill("$B"), ["run|x/b", "run|y z/b"]);
        assert_eq!(fill(&["${", "C:-d}/$E"].concat()), ["run|d/$E"]);
        assert_eq!(fill("$C$1"), ["run|$C$1"]);
        assert_eq!(fill("$LOOP"), ["$"]);
    }
}
