use super::super::super::tree::Id;
use super::super::super::words::literal;
use super::flat::{has_glob, searched_text};
use super::tool::{base, utility};
use super::{Lint, Severity, mark};
use crate::ast::{Command, Word};
use crate::walk::Node;

const FIND_PATTERNS: &[&str] = &[
    "-name",
    "-iname",
    "-path",
    "-ipath",
    "-wholename",
    "-iwholename",
    "-regex",
    "-iregex",
    "-lname",
    "-ilname",
];

const PLAIN_SEARCH: &[&str] = &[
    "only-matching",
    "fixed-strings",
    "include",
    "exclude",
    "exclude-dir",
];

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        let Node::Command(Command::Call(call)) = tree.node(id) else {
            continue;
        };
        let Some(name) = call.args.first().and_then(literal) else {
            continue;
        };
        if utility(&call.args).as_deref() == Some("find") {
            unfinished(lint, id);
        }
        match base(&name) {
            "tr" => translated(lint, id),
            "find" => found(lint, id),
            "grep" => searched(lint, id, call.args.get(1..).unwrap_or_default()),
            _ => {}
        }
    }
}

fn translated(lint: &mut Lint<'_, '_>, id: Id) {
    for (word_id, word) in lint.tree.words(id).skip(1) {
        if has_glob(word) {
            mark(
                lint,
                2060,
                Severity::Warning,
                word_id,
                "Quote this set, or the shell can replace it with matching file names.",
            );
        }
    }
}

fn found(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let mut pattern = false;
    for (word_id, word) in tree.words(id).skip(1) {
        if pattern && has_glob(word) {
            mark(
                lint,
                2061,
                Severity::Warning,
                word_id,
                "Quote this pattern so that `find` gets it and not the shell.",
            );
        }
        pattern = literal(word).is_some_and(|text| FIND_PATTERNS.contains(&text.as_str()));
    }
}

fn unfinished(lint: &mut Lint<'_, '_>, id: Id) {
    let mut running = false;
    let mut last = id;
    for (word_id, word) in lint.tree.words(id) {
        match literal(word).as_deref() {
            Some("-exec" | "-execdir" | "-ok" | "-okdir") => running = true,
            Some(";" | "+") => running = false,
            _ => {}
        }
        last = word_id;
    }
    if running {
        mark(
            lint,
            2067,
            Severity::Error,
            last,
            "This `find` action has no end. Add `\\;` or `+` after the command.",
        );
    }
}

fn searched(lint: &mut Lint<'_, '_>, id: Id, args: &[Word]) {
    let texts: Vec<String> = args.iter().map(searched_text).collect();
    let mut ended = false;
    let Some(at) = texts
        .iter()
        .position(|text| std::mem::replace(&mut ended, text == "--") || !text.starts_with('-'))
    else {
        return;
    };
    let (Some(text), Some(word)) = (texts.get(at), args.get(at)) else {
        return;
    };
    let Some((word_id, _)) = lint.tree.words(id).nth(at + 1) else {
        return;
    };
    if has_glob(word) {
        mark(
            lint,
            2062,
            Severity::Warning,
            word_id,
            "Quote this pattern so that `grep` gets it and not the shell.",
        );
    }
    let plain = texts
        .iter()
        .take_while(|text| *text != "--")
        .any(|text| plain_search(text));
    if looks_like_glob(text) && !plain {
        mark(
            lint,
            2063,
            Severity::Warning,
            word_id,
            "`grep` reads a regular expression, and this looks like a file pattern.",
        );
    }
}

fn looks_like_glob(text: &str) -> bool {
    let mut chars = text.chars();
    let first = chars.next();
    first == Some('*')
        || first.is_some_and(|c| !matches!(c, '.' | '\\' | '\0'))
            && chars.next() == Some('*')
            && chars.next().is_none()
}

fn plain_search(arg: &str) -> bool {
    if let Some(name) = arg.strip_prefix("--") {
        return PLAIN_SEARCH.contains(&name.split('=').next().unwrap_or_default());
    }
    arg.strip_prefix('-')
        .is_some_and(|flags| flags.contains(['o', 'F']))
}
