use super::super::tree::Id;
use super::super::words::{literal, unescape};
use super::commands::{Cmd, flagged, flags, leading, word_span};
use super::{Lint, Severity};
use crate::ast::{Word, WordPart};
use crate::lint::names;
use crate::token::Token;

const HELD: char = '\u{1}';
const HOLE: char = '\u{2}';
const QUOTED_STAR: char = '\u{3}';
const MAX_FORMS: usize = 256;

pub(super) fn check(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    match cmd.base().as_deref() {
        Some("rm") => remove(lint, cmd),
        Some("mkdir") => create(lint, cmd),
        Some("tr") => translate(lint, cmd),
        Some("egrep") => {
            let span = cmd.word(lint.tree);
            lint.span(
                2196,
                Severity::Info,
                span,
                "`egrep` is obsolete. Use `grep -E`.",
            );
        }
        _ => {}
    }
}

fn remove(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    let recursive = flagged(cmd.rest(), &["r", "R", "recursive"])
        || cmd.rest().iter().any(|(_, word)| {
            literal(word).is_none()
                && leading(word)
                    .strip_prefix('-')
                    .is_some_and(|rest| !rest.starts_with('-'))
        });
    for (id, word) in cmd.rest() {
        if destroys(word, recursive) {
            let span = word_span(lint.tree, *id);
            lint.span(
                2115,
                Severity::Warning,
                span,
                "This removes a system folder when the variable is empty. Stop on that with `:?` inside the braces.",
            );
        }
    }
}

fn destroys(word: &Word, recursive: bool) -> bool {
    let mut text = Vec::new();
    outline(&word.parts, false, &mut text);
    let extended = word
        .parts
        .iter()
        .any(|part| matches!(part, WordPart::Glob(_)));
    text.contains(&(HOLE, true))
        && forms(&text)
            .iter()
            .any(|form| empties(form, recursive, extended))
}

fn empties(form: &str, recursive: bool, extended: bool) -> bool {
    form.contains(HOLE) && is_system(&form.replace(HOLE, ""), recursive, extended)
}

pub(super) fn is_system_folder(word: &Word, recursive: bool) -> bool {
    let mut text = Vec::new();
    outline(&word.parts, false, &mut text);
    forms(&text)
        .iter()
        .any(|form| !form.contains([HOLE, HELD]) && is_system(form, recursive, false))
}

fn is_system(form: &str, recursive: bool, extended: bool) -> bool {
    let Some(rest) = form.strip_prefix('/') else {
        return false;
    };
    let mut path: Vec<&str> = Vec::new();
    for step in rest.split('/') {
        match step {
            "" | "." => {}
            ".." => _ = path.pop(),
            step => path.push(step),
        }
    }
    let is_star = |c| c == '*' || c == QUOTED_STAR;
    while path.pop_if(|step| step.chars().all(is_star)).is_some() {}
    (recursive || extended || form.contains('*')) && names::is_system_folder(&path)
}

const fn plain(c: char) -> (char, bool) {
    (if c == '*' { QUOTED_STAR } else { c }, true)
}

fn outline(parts: &[WordPart], quoted: bool, text: &mut Vec<(char, bool)>) {
    for part in parts {
        match part {
            WordPart::Lit(lit) if quoted => {
                text.extend(unescape(&lit.value, true).chars().map(plain));
            }
            WordPart::Lit(lit) => {
                let mut chars = lit.value.chars();
                while let Some(c) = chars.next() {
                    match c {
                        '\\' => text.extend(chars.next().map(plain)),
                        c => text.push((c, false)),
                    }
                }
            }
            WordPart::Single(single) => text.extend(single.value.chars().map(plain)),
            WordPart::Double(double) => outline(&double.parts, true, text),
            WordPart::Param(param)
                if param.exp.as_ref().is_some_and(|exp| {
                    matches!(exp.op, Token::ColQuest | Token::ColMinus | Token::ColAssgn)
                }) =>
            {
                text.push((HELD, true));
            }
            _ => text.push((HOLE, true)),
        }
    }
}

fn forms(text: &[(char, bool)]) -> Vec<String> {
    let mut found = Vec::new();
    let mut open = vec![text.to_vec()];
    while let Some(text) = open.pop() {
        match brace(&text) {
            Some(more) if open.len() + found.len() + more.len() <= MAX_FORMS => open.extend(more),
            _ => found.push(text.iter().map(|(c, _)| c).collect()),
        }
    }
    found
}

fn brace(text: &[(char, bool)]) -> Option<Vec<Vec<(char, bool)>>> {
    let mut starts = text
        .iter()
        .enumerate()
        .filter(|(_, c)| **c == ('{', false))
        .map(|(at, _)| at);
    starts.find_map(|start| {
        let mut depth = 0_usize;
        let mut commas = vec![start];
        for (at, c) in text.iter().enumerate().skip(start + 1) {
            match c {
                ('{', false) => depth += 1,
                (',', false) if depth == 0 => commas.push(at),
                ('}', false) if depth == 0 => {
                    commas.push(at);
                    let head = text.get(..start)?;
                    let tail = text.get(at + 1..)?;
                    return (commas.len() > 2).then(|| {
                        commas
                            .windows(2)
                            .filter_map(|pair| match pair {
                                [from, to] => text.get(from + 1..*to),
                                _ => None,
                            })
                            .map(|inner| {
                                let inner: Vec<(char, bool)> = inner
                                    .iter()
                                    .map(
                                        |(c, quoted)| {
                                            if *c == '*' { plain(*c) } else { (*c, *quoted) }
                                        },
                                    )
                                    .collect();
                                [head, &inner, tail].concat()
                            })
                            .collect()
                    });
                }
                ('}', false) => depth -= 1,
                _ => {}
            }
        }
        None
    })
}

fn create(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    let args = cmd.rest();
    if !flagged(args, &["p", "parents"]) || !args.iter().skip(1).any(|(_, word)| nested(word)) {
        return;
    }
    let mode = flags(args)
        .into_iter()
        .find(|(_, flag)| flag == "m" || flag.split('=').next() == Some("mode"));
    if let Some((id, _)) = mode {
        lint.at(
            2174,
            Severity::Warning,
            id,
            "With `-p`, the mode applies to the last folder only.",
        );
    }
}

fn nested(word: &Word) -> bool {
    let text = literal(word);
    if super::commands::has_glob(word) {
        return true;
    }
    text.is_none_or(|text| {
        let mut rest = text.as_str();
        while let Some(next) = rest.strip_prefix("./").or_else(|| rest.strip_prefix("../")) {
            rest = next;
        }
        rest.contains('/')
    })
}

fn translate(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    for (id, word) in cmd.rest() {
        set(lint, *id, word);
    }
}

fn set(lint: &mut Lint<'_, '_>, id: Id, word: &Word) {
    let Some(text) = literal(word).filter(|_| !super::commands::has_glob(word)) else {
        return;
    };
    let mut report = |code, message: &str| {
        let span = word_span(lint.tree, id);
        lint.span(code, Severity::Info, span, message);
    };
    match text.as_str() {
        "a-z" => report(
            2018,
            "Use `[:lower:]` to include accents and other alphabets.",
        ),
        "A-Z" => report(
            2019,
            "Use `[:upper:]` to include accents and other alphabets.",
        ),
        _ => {}
    }
    if text.starts_with('-') {
        return;
    }
    if !text.contains("[:") && repeats(&text) {
        report(2020, "`tr` replaces sets of characters, not words.");
    }
    if text.len() > 2
        && text.starts_with('[')
        && text.ends_with(']')
        && !text.contains('*')
        && !text
            .get(1..)
            .is_some_and(|rest| rest.starts_with([':', '=']))
    {
        report(2021, "`tr` takes these brackets as characters to replace.");
    }
}

fn repeats(text: &str) -> bool {
    let mut seen = std::collections::HashSet::new();
    text.chars()
        .filter(|c| c.is_alphabetic())
        .any(|c| !seen.insert(c))
}
