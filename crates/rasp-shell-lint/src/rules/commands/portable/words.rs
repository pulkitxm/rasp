use rasp_shell::Token;
use rasp_shell::ast::{ExtGlob, TestExpr, Word, WordPart};

use super::Notes;
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Role, offset};

pub(super) fn patterns(script: &Script<'_>, found: &mut Found) {
    let Some(mut notes) = Notes::of(script, found) else {
        return;
    };
    for (id, word) in script.words() {
        if matches!(
            script.tree.role(id),
            Role::Heredoc
                | Role::ParamWord(_)
                | Role::ReplaceFrom
                | Role::ReplaceTo
                | Role::Arithm
                | Role::Name
        ) {
            continue;
        }
        for span in braces(script.text, word) {
            notes.add(3009, span, "a list or range in braces");
        }
        let is_regex = is_regex(script, id);
        for part in &word.parts {
            match part {
                WordPart::Glob(glob) => groups(&mut notes, glob),
                WordPart::Lit(_) if !is_regex => {
                    let start = offset(part.pos());
                    let source = script.text.get(start..offset(part.end()));
                    for (from, to) in negated(source.unwrap_or_default()) {
                        notes.add(
                            3026,
                            (start + from, start + to),
                            "[^...] in place of [!...]",
                        );
                    }
                }
                _ => {}
            }
        }
    }
}

fn is_regex(script: &Script<'_>, word: Id) -> bool {
    let tree = &script.tree;
    tree.parent(word)
        .filter(|test| tree.role(*test) == Role::TestRight)
        .and_then(|test| tree.parent(test))
        .is_some_and(|test| {
            matches!(tree.node(test), Some(Node::Test(TestExpr::Binary(test)))
                if test.op == Token::TsReMatch)
        })
}

fn groups(notes: &mut Notes<'_, '_, '_>, glob: &ExtGlob) {
    let start = offset(glob.op_pos);
    let end = offset(glob.pattern.end) + 1;
    let source = notes.script.text.get(start..end).unwrap_or_default();
    let mut open = Vec::new();
    let mut before = None;
    for (at, letter) in source.char_indices() {
        match letter {
            '(' => open
                .push(before.filter(|(_, letter)| matches!(letter, '@' | '?' | '*' | '+' | '!'))),
            ')' => {
                if let Some(Some((from, _))) = open.pop() {
                    notes.add(
                        3002,
                        (start + from, start + at + 1),
                        "a pattern group such as @(...)",
                    );
                }
            }
            _ => {}
        }
        before = Some((at, letter));
    }
}

struct Open {
    at: usize,
    is_list: bool,
}

fn braces(text: &str, word: &Word) -> Vec<(usize, usize)> {
    let mut open: Vec<Open> = Vec::new();
    let mut spans = Vec::new();
    for part in &word.parts {
        let WordPart::Lit(lit) = part else {
            continue;
        };
        let start = offset(lit.pos);
        let source = text.get(start..offset(lit.end)).unwrap_or_default();
        let mut letters = source.char_indices().peekable();
        while let Some((at, letter)) = letters.next() {
            match letter {
                '\\' => _ = letters.next(),
                '{' => open.push(Open {
                    at: start + at,
                    is_list: false,
                }),
                ',' => {
                    if let Some(last) = open.last_mut() {
                        last.is_list = true;
                    }
                }
                '.' if letters.peek().is_some_and(|(_, next)| *next == '.') => {
                    if let Some(last) = open.last_mut() {
                        last.is_list = true;
                    }
                }
                '}' => match open.pop() {
                    Some(last) if last.is_list => spans.push((last.at, start + at + 1)),
                    _ => open.clear(),
                },
                _ => {}
            }
        }
    }
    spans
}

fn negated(source: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut from = 0;
    while let Some(open) = source.get(from..).and_then(|rest| rest.find(['[', '\\'])) {
        let open = from + open;
        let rest = source.get(open..).unwrap_or_default();
        if rest.starts_with('\\') {
            let skipped = rest.chars().nth(1).map_or(0, char::len_utf8);
            from = open + 1 + skipped;
            continue;
        }
        let Some(length) = class(rest) else {
            from = open + 1;
            continue;
        };
        if rest.get(..length).is_some_and(|class| class.contains("[^")) {
            spans.push((open, open + length));
        }
        from = open + length;
    }
    spans
}

fn class(text: &str) -> Option<usize> {
    let mut at = 1;
    if text.get(at..)?.starts_with(['^', '!']) {
        at += 1;
    }
    if text.get(at..)?.starts_with(']') {
        at += 1;
    }
    loop {
        let rest = text.get(at..)?;
        let next = rest.chars().next()?;
        if next == ']' {
            return Some(at + 1);
        }
        at += match rest.strip_prefix("[:").and_then(|rest| rest.find(":]")) {
            Some(length) => length + 4,
            None => next.len_utf8(),
        };
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn lists_in_braces_are_named() {
        assert_eq!(
            places(3009, "sh", "echo {1..3} a{b,$c}d {,.x}"),
            ["1:6-1:12", "1:14-1:20", "1:22-1:27"]
        );
        assert_eq!(
            places(3009, "dash", "echo {a,{b,c}} {{a}}"),
            ["1:6-1:15", "1:9-1:14"]
        );
        assert_eq!(
            places(
                3009,
                "sh",
                "echo {} {a} \"{a,b}\" \\{a,b} {a\\,b} ${x:-{a,b}} {a,b"
            ),
            [""; 0]
        );
        assert_eq!(places(3009, "bash", "echo {a,b}"), [""; 0]);
    }

    #[test]
    fn negated_classes_need_an_exclamation_mark() {
        assert_eq!(
            places(3026, "sh", "echo [^a] x[^]b]y [^[:alpha:]]"),
            ["1:6-1:10", "1:12-1:17", "1:19-1:31"]
        );
        assert_eq!(
            places(3026, "sh", "echo [!a] [^] '[^a]' \\[^a] [^$b] ${x#[^a]}"),
            [""; 0]
        );
    }

    #[test]
    fn pattern_groups_are_named() {
        assert_eq!(
            places(3002, "dash", "echo a@(b|!(c)) '@(a)'"),
            ["1:7-1:16", "1:11-1:15"]
        );
    }
}
