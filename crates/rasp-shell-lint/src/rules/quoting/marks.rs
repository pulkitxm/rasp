use rasp_shell::Token;
use rasp_shell::ast::{DblQuoted, SubstForm, TestExpr, Word, WordPart};

use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Role, offset};
use crate::words;

pub(super) fn single(script: &Script<'_>, found: &mut Found) {
    for (_, word) in script.words() {
        for (at, part) in word.parts.iter().enumerate() {
            let WordPart::Single(quoted) = part else {
                continue;
            };
            let close = offset(quoted.right);
            if quoted.dollar {
                continue;
            }
            if quoted.value.ends_with('\\') {
                let place = close - 1;
                found.add(
                    1003,
                    (place, place),
                    "a backslash cannot keep a single quote inside single quotes: write '\\'' for one",
                );
            }
            for (at, _) in quoted.value.match_indices(['\u{2018}', '\u{2019}']) {
                let place = offset(quoted.left) + 1 + at;
                found.add(
                    1112,
                    (place, place),
                    "this is a typographic quote, which the shell takes as text",
                );
            }
            let follows = matches!(word.parts.get(at + 1), Some(WordPart::Lit(lit))
                if lit.value.starts_with(|letter: char| letter.is_ascii_alphabetic()));
            if follows && quoted.value.ends_with(char::is_alphabetic) {
                found.add(
                    1011,
                    (close, close),
                    "this apostrophe ends the single quotes",
                );
            }
        }
    }
}

pub(super) fn long(script: &Script<'_>, found: &mut Found) {
    for (_, word) in script.words() {
        for pair in word.parts.windows(2) {
            let [WordPart::Double(quoted), next] = pair else {
                continue;
            };
            let goes_on = match next {
                WordPart::Lit(lit) => lit
                    .value
                    .starts_with(|letter: char| letter.is_alphanumeric() || letter == '_'),
                WordPart::Param(_) => true,
                WordPart::Cmd(subst) => subst.form == SubstForm::Parens,
                _ => false,
            };
            let starts_below = matches!(quoted.parts.first(), Some(WordPart::Lit(lit))
                if lit.value.starts_with('\n'));
            let is_long = quoted
                .parts
                .iter()
                .any(|part| matches!(part, WordPart::Lit(lit) if lit.value.contains('\n')));
            if goes_on && is_long && !starts_below {
                let (start, end) = (offset(quoted.left), offset(quoted.right));
                found.add(
                    1078,
                    (start, start),
                    "these double quotes go over several lines: is the closing one missing?",
                );
                found.add(
                    1079,
                    (end, end),
                    "this closes the double quotes, but the text after it looks as if they should open here",
                );
            }
        }
    }
}

const KEYWORDS: &[&str] = &["do", "done", "esac", "fi", "then"];

pub(super) fn keywords(script: &Script<'_>, found: &mut Found) {
    for (id, word) in script.words() {
        if matches!(
            script.tree.role(id),
            Role::Arg(0)
                | Role::Pattern
                | Role::Heredoc
                | Role::Arithm
                | Role::ParamWord(_)
                | Role::Name
        ) {
            continue;
        }
        if let [WordPart::Lit(lit)] = word.parts.as_slice()
            && KEYWORDS.contains(&lit.value.as_str())
        {
            let start = offset(lit.pos);
            found.add(
                1010,
                (start, start),
                format!(
                    "{} is a plain word here: put ; or a new line in front of it",
                    lit.value
                ),
            );
        }
    }
}

pub(super) fn indexes(script: &Script<'_>, found: &mut Found) {
    for (id, param) in script.params() {
        if !param.short
            || !script.source(id).starts_with('$')
            || !words::param_name(param).is_some_and(words::is_name)
        {
            continue;
        }
        let (start, end) = script.span(id);
        let is_indexed = param.index.is_some()
            || script
                .text
                .get(end..)
                .is_some_and(|rest| rest.starts_with('['));
        if is_indexed {
            found.add(
                1087,
                (start, start),
                "an element of an array needs braces, as in ${array[0]}",
            );
        }
    }
}

pub(super) fn backslashes(script: &Script<'_>, found: &mut Found) {
    for (id, word) in script.words() {
        if !reads_backslashes(script, id) {
            continue;
        }
        let names_command = script.tree.role(id) == Role::Arg(0);
        for (index, part) in word.parts.iter().enumerate() {
            let WordPart::Lit(lit) = part else {
                continue;
            };
            let mut letters = lit.value.char_indices();
            while let Some((at, letter)) = letters.next() {
                if letter != '\\' {
                    continue;
                }
                let Some((_, next)) = letters.next() else {
                    break;
                };
                if names_command && index == 0 && at == 0 {
                    continue;
                }
                let place = offset(lit.pos) + at;
                match next {
                    't' | 'r' | 'n' => found.add(
                        1012,
                        (place, place),
                        format!("\\{next} is the letter {next} here: write \"$(printf '\\{next}')\" for the character"),
                    ),
                    _ if is_plain(next) => found.add(
                        1001,
                        (place, place),
                        format!("\\{next} is the same as {next} here"),
                    ),
                    _ => {}
                }
            }
        }
    }
}

fn is_plain(letter: char) -> bool {
    letter.is_alphanumeric() || matches!(letter, '_' | '%' | '=' | '^' | '-' | '/' | ':')
}

fn reads_backslashes(script: &Script<'_>, id: Id) -> bool {
    let tree = &script.tree;
    match tree.role(id) {
        Role::Heredoc
        | Role::Arithm
        | Role::Name
        | Role::ParamWord(_)
        | Role::ReplaceFrom
        | Role::ReplaceTo => false,
        Role::TestWord => !is_regex(script, id),
        Role::Target => !tree.parent(id).is_some_and(|parent| {
            matches!(tree.node(parent), Some(Node::Redirect(redirect)) if redirect.is_hdoc())
        }),
        _ => true,
    }
}

fn is_regex(script: &Script<'_>, id: Id) -> bool {
    script.tree.ancestors(id).take(2).any(|parent| {
        matches!(script.tree.node(parent), Some(Node::Test(TestExpr::Binary(test)))
            if test.op == Token::TsReMatch)
    })
}

pub(super) fn gaps(script: &Script<'_>, found: &mut Found) {
    for (id, word) in script.words() {
        if script.tree.role(id) == Role::TestWord && is_regex(script, id) {
            continue;
        }
        for pair in word.parts.windows(2) {
            if let [WordPart::Single(before), WordPart::Lit(lit)] = pair
                && !before.dollar
                && lit
                    .value
                    .chars()
                    .all(|letter| letter.is_alphanumeric() || letter == '\\')
                && lit.value.contains(char::is_alphanumeric)
            {
                found.add(
                    2026,
                    (offset(lit.pos), offset(lit.end)),
                    "this text is outside the single quotes: is a quote missing or one too many?",
                );
            }
        }
        for pair in word.parts.windows(2) {
            if let [WordPart::Double(before), WordPart::Double(after)] = pair {
                on_two_lines(before, after, found);
            }
        }
        for three in word.parts.windows(3) {
            if let [WordPart::Double(before), middle, WordPart::Double(after)] = three
                && !before.dollar
                && !after.dollar
            {
                between_double(word, before, middle, after, found);
            }
        }
    }
}

fn on_two_lines(before: &DblQuoted, after: &DblQuoted, found: &mut Found) {
    let end = offset(before.right) + 1;
    if !before.dollar && !after.dollar && offset(after.left) > end && !are_values(before, after) {
        found.add(
            2140,
            (end, end),
            "the quotes end here and open again on the next line: escape them with a backslash if they belong to the text",
        );
    }
}

fn between_double(
    word: &Word,
    before: &DblQuoted,
    middle: &WordPart,
    after: &DblQuoted,
    found: &mut Found,
) {
    match middle {
        WordPart::Param(param) => found.add(
            2027,
            (offset(param.pos()), offset(param.end())),
            "the quotes around this value end before it and leave it unquoted: remove them, or escape them",
        ),
        WordPart::Cmd(subst) if subst.form == SubstForm::Parens => found.add(
            2027,
            (offset(middle.pos()), offset(middle.end())),
            "the quotes around this output end before it and leave it unquoted: remove them, or escape them",
        ),
        WordPart::Lit(lit)
            if !words::has_glob(&lit.value)
                && !lit.value.contains(['{', ' '])
                && !matches!(lit.value.as_str(), "=" | ":" | "/")
                && !lit.value.ends_with("$@")
                && !are_values(before, after)
                && !super::braces::separates(word, lit) =>
        {
            found.add(
                2140,
                (offset(lit.pos), offset(lit.end)),
                "this text is outside the double quotes: escape the quotes with a backslash if they belong to the text",
            );
        }
        _ => {}
    }
}

const fn are_values(before: &DblQuoted, after: &DblQuoted) -> bool {
    is_value(before) && is_value(after)
}

const fn is_value(quoted: &DblQuoted) -> bool {
    matches!(
        quoted.parts.as_slice(),
        [WordPart::Param(_) | WordPart::Cmd(_)]
    )
}

pub(super) fn aliases(script: &Script<'_>, found: &mut Found) {
    for call in script.named(&["alias"]) {
        for arg in call.args() {
            let value = script
                .tree
                .children(arg.id)
                .find_map(|id| expanded(script, id));
            if let Some(value) = value {
                found.add(
                    2139,
                    script.span(value),
                    "this is expanded when the alias is made, not when it is used: use single quotes if that is not wanted",
                );
            }
        }
    }
}

fn expanded(script: &Script<'_>, id: Id) -> Option<Id> {
    match script.tree.node(id)? {
        Node::Part(WordPart::Param(_) | WordPart::Cmd(_)) => Some(id),
        Node::Part(WordPart::Double(_)) => {
            script.tree.children(id).find_map(|id| expanded(script, id))
        }
        _ => None,
    }
}

pub(super) fn brackets(script: &Script<'_>, found: &mut Found) {
    for (id, word) in script.words() {
        if !reads_backslashes(script, id) || is_exempt(script, id) {
            continue;
        }
        for part in &word.parts {
            let WordPart::Lit(lit) = part else {
                continue;
            };
            let text = lit.value.as_str();
            let mut from = 0;
            while let Some((start, end)) = words::bracket(text, from) {
                from = end;
                let inside = text.get(start + 1..end - 1).unwrap_or_default();
                let is_key = start == 0
                    && text.get(end..).is_some_and(|rest| rest.starts_with('='))
                    && script.tree.role(id) == Role::Value;
                if repeats(inside) && !is_key {
                    let base = offset(lit.pos);
                    found.add(
                        2102,
                        (base + start, base + end),
                        "brackets stand for one of the characters in them, and one is there twice",
                    );
                }
            }
        }
    }
}

fn is_exempt(script: &Script<'_>, id: Id) -> bool {
    matches!(script.tree.role(id), Role::Arg(_))
        && script
            .tree
            .parent(id)
            .and_then(|parent| script.call(parent))
            .is_some_and(|call| call.is(&["tr", "read"]))
}

fn repeats(inside: &str) -> bool {
    let inside = inside.strip_prefix(['!', '^']).unwrap_or(inside);
    if inside.starts_with(':') && inside.ends_with(':') || inside.contains("--") {
        return false;
    }
    let mut seen = Vec::new();
    let mut letters = inside.chars();
    while let Some(letter) = letters.next() {
        if letter == '\\' {
            _ = letters.next();
        } else if letter != '-' && seen.contains(&letter) {
            return true;
        } else {
            seen.push(letter);
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_quote_may_end_too_early() {
        assert_eq!(places(1003, "bash", "a 'b\\' 'c'"), ["1:5-1:5"]);
        assert_eq!(places(1011, "bash", "a 'don't 'b.'c 'd'\"e\""), ["1:7-1:7"]);
        assert_eq!(
            places(1112, "bash", "a 'b\u{2019}c' \"\u{2019}\""),
            ["1:5-1:5"]
        );
        assert_eq!(places(1078, "bash", "a \"b\nc\"d\necho \"e\""), ["1:3-1:3"]);
        assert_eq!(places(1079, "bash", "a \"b\nc\"d\necho \"e\""), ["2:2-2:2"]);
    }

    #[test]
    fn words_that_look_like_syntax() {
        assert_eq!(
            places(1010, "bash", "a b done; for i in 1 2; do :; done"),
            ["1:5-1:5"]
        );
        assert_eq!(places(1010, "bash", "a 'done' \"fi\" else"), [""; 0]);
        assert_eq!(
            places(1087, "bash", "a $b[1] \"$c[$d]\" ${e}[1] $1[2]"),
            ["1:3-1:3", "1:10-1:10"]
        );
    }

    #[test]
    fn a_backslash_does_nothing_to_a_letter() {
        assert_eq!(
            places(1001, "bash", "\\a \\b \\. c\\:d \"\\e\""),
            ["1:4-1:4", "1:11-1:11"]
        );
        assert_eq!(places(1012, "bash", "tr \\t \\n"), ["1:4-1:4", "1:7-1:7"]);
        assert_eq!(
            places(1001, "bash", "[[ a =~ \\d ]]; echo ${b#\\d}"),
            [""; 0]
        );
    }

    #[test]
    fn text_between_quotes() {
        assert_eq!(
            places(2140, "bash", "a {\"b\",\"c\"} {\"b\"c\"d\",e} \"b\",\"c\""),
            ["1:17-1:18", "1:28-1:29"]
        );
        assert_eq!(
            places(2140, "bash", "a \"b\"\\\n\"c\" \"$b\"\\\n\"$c\" \"b\"\"c\""),
            ["1:6-1:6"]
        );
        assert_eq!(
            places(2140, "bash", "a \"b\"c\"d\" \"b\"=\"d\" \"$b\"c\"$d\""),
            ["1:6-1:7"]
        );
        assert_eq!(
            places(2027, "bash", "a \"b\"$c\"d\" \"b\"$c$d\"e\" \"b\"`c`\"d\""),
            ["1:6-1:8"]
        );
        assert_eq!(
            places(2026, "bash", "a 'b'c'd' 'b'/'d' 'e'f.g"),
            ["1:6-1:7"]
        );
    }

    #[test]
    fn an_alias_is_expanded_early() {
        assert_eq!(
            places(2139, "bash", "alias a=\"$b $c\" d='$e' f"),
            ["1:10-1:12"]
        );
    }

    #[test]
    fn brackets_hold_each_character_once() {
        assert_eq!(
            places(2102, "bash", "ls [foo]* [ab] [[:alpha:]] b[11]"),
            ["1:4-1:9", "1:29-1:33"]
        );
        assert_eq!(places(2102, "bash", "tr [aa] b; [[ a =~ [aa] ]]"), [""; 0]);
    }
}
