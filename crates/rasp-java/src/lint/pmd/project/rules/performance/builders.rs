use std::collections::HashSet;

use super::support::{argument_of, builder_arguments, is_concatenation, receiver, string_literal};
use crate::ast::{Flags, Id, LiteralKind};
use crate::lint::pmd::expressions::variable_access;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::{File, Violation, tree};

const CHARACTER: Kind = ("AppendCharacterWithChar", 3);
const CONCATENATED: Kind = ("InefficientStringBuffering", 3);
const LENGTH: Kind = ("UseStringBufferLength", 3);

pub(super) fn single_characters(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, _) in file.nodes() {
        if string_literal(file, id) != Some(1) {
            continue;
        }
        let Some(call) = argument_of(file, id) else {
            continue;
        };
        let Some((_, "append", [_])) = tree::called(file, call) else {
            continue;
        };
        let owner = types.call(call).sig.owner;
        if types.is_exactly(owner, "java.lang.StringBuilder")
            || types.is_exactly(owner, "java.lang.StringBuffer")
        {
            let message = "Avoid appending characters as strings in StringBuffer.append.";
            report(file, found, CHARACTER, tree::location(file, id), message);
        }
    }
}

pub(super) fn concatenated(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _) in file.nodes() {
        let Some([arg]) = builder_arguments(file, id) else {
            continue;
        };
        let arg = tree::strip(file, *arg);
        if is_concatenation(file, arg) && file.types().constant(arg).is_none() {
            let message = "Avoid concatenating nonliterals in a StringBuffer/StringBuilder constructor or append().";
            report(
                file,
                found,
                CONCATENATED,
                tree::location(file, arg),
                message,
            );
        }
    }
}

fn is_empty_text(file: &File<'_>, id: Id) -> bool {
    let id = tree::strip(file, id);
    let node = &file.ast[id];
    tree::is_literal(file, id, LiteralKind::String) && node.end - node.start == 2
}

fn empty_constants<'s>(file: &File<'s>) -> HashSet<&'s str> {
    tree::variables(file)
        .filter(|(id, variable)| {
            !variable.enum_constant
                && variable.init.is_some_and(|init| is_empty_text(file, init))
                && tree::effective(file, *id).contains(Flags::FINAL)
        })
        .map(|(_, variable)| variable.name)
        .collect()
}

fn is_any_builder(file: &File<'_>, id: Id) -> bool {
    let types = file.types();
    types.is_a(id, "java.lang.StringBuilder") || types.is_a(id, "java.lang.StringBuffer")
}

#[expect(
    clippy::manual_let_else,
    reason = "the match shows both outcomes side by side"
)]
pub(super) fn lengths(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    let mut constants = None;
    for (id, _) in file.nodes() {
        let (name, args) = match tree::called(file, id) {
            Some((Some(_), name @ ("length" | "equals"), args)) => (name, args),
            _ => continue,
        };
        let Some(text) = receiver(file, id) else {
            continue;
        };
        if !matches!(tree::called(file, text), Some((_, "toString", []))) {
            continue;
        }
        let is_wasteful = match args {
            [] => name == "length" && types.matches(text, "java.lang.CharSequence#toString()"),
            [other] if name == "equals" => {
                let other = tree::strip(file, *other);
                let mut is_constant = || {
                    variable_access(file, other).is_some_and(|name| {
                        constants
                            .get_or_insert_with(|| empty_constants(file))
                            .contains(name)
                    })
                };
                (is_empty_text(file, other) || is_constant())
                    && receiver(file, text).is_some_and(|owner| is_any_builder(file, owner))
                    && types.matches(id, "_#equals(_)")
            }
            _ => false,
        };
        if is_wasteful {
            let message = "This is an inefficient use of CharSequence.toString; call CharSequence.length instead.";
            report(file, found, LENGTH, tree::location(file, id), message);
        }
    }
}
