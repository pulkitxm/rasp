use super::super::super::flow::{has_braces, plain};
use super::super::{Lint, Severity};
use super::{Arg, has_pattern};
use crate::ast::{ArithmExpr, ParamPrefix, Word, WordPart};

fn takes_many(word: &Word) -> bool {
    word.parts.iter().any(|part| match part {
        WordPart::Lit(lit) => has_pattern(&lit.value) || has_braces(&lit.value),
        WordPart::Param(_) | WordPart::Glob(_) => true,
        WordPart::Double(double) => double.parts.iter().any(|part| match part {
            WordPart::Param(param) => {
                let all = param.param.as_ref().is_some_and(|name| name.value == "@")
                    || matches!(&param.index, Some(ArithmExpr::Word(word)) if plain(word) == Some("@"));
                match param.prefix {
                    ParamPrefix::None => all,
                    ParamPrefix::Length => false,
                    _ => true,
                }
            }
            _ => false,
        }),
        _ => false,
    })
}

const LENGTHS: [&str; 8] = ["hh", "h", "ll", "l", "L", "j", "z", "t"];
const TYPES: &str = "diouxXfFeEgGaAcsbqQSC";

fn fields(format: &str) -> Vec<bool> {
    let mut found = Vec::new();
    let mut rest = format;
    while let Some((_, after)) = rest.split_once('%') {
        rest = after;
        if let Some(after) = rest.strip_prefix('%') {
            rest = after;
            continue;
        }
        if let Some(after) = rest.strip_prefix('(') {
            found.push(true);
            rest = after.split_once(")T").map_or(after, |(_, after)| after);
            continue;
        }
        let head = rest.trim_start_matches(|c: char| {
            c.is_ascii_digit() || matches!(c, '-' | '+' | ' ' | '#' | '\'' | '.' | '*')
        });
        let flags = rest.strip_suffix(head).unwrap_or_default();
        let head = LENGTHS
            .iter()
            .find_map(|size| head.strip_prefix(size))
            .unwrap_or(head);
        let mut chars = head.chars();
        let Some(kind) = chars.next() else {
            if !rest.is_empty() {
                found.push(false);
            }
            break;
        };
        if TYPES.contains(kind) {
            let sized = flags.trim_start_matches(['-', '+', ' ', '#', '0']);
            let stars = match sized {
                "*" | "*." | ".*" => 1,
                "**" | "*.*" => 2,
                _ => 0,
            };
            found.extend(std::iter::repeat_n(false, stars));
        }
        rest = chars.as_str();
        found.push(false);
    }
    found
}

pub(super) fn check(lint: &mut Lint<'_, '_>, args: &[Arg], words: &[Word]) {
    let mut at = 0;
    while let Some(text) = args.get(at).and_then(|arg| arg.text.as_deref()) {
        match text {
            "-v" => at += 2,
            "--" => {
                at += 1;
                break;
            }
            _ if text.starts_with("-v") => at += 1,
            _ => break,
        }
    }
    let Some(format) = args.get(at) else {
        return;
    };
    let Some(text) = &format.text else {
        return;
    };
    let values = words.get(at + 1..).unwrap_or_default();
    let fields = fields(text);
    if fields.is_empty() || values.iter().any(takes_many) {
        return;
    }
    let count = values.len();
    let used = count.checked_rem(fields.len()).unwrap_or_default();
    if used == 0 && count > 0 {
        return;
    }
    if fields.iter().skip(used).all(|date| *date) {
        return;
    }
    lint.span(
        2183,
        Severity::Warning,
        format.span(),
        "The format takes another number of values than it gets.",
    );
}
