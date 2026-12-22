use super::super::super::tree::{Id, Tree};
use super::super::super::words::{assign_name, literal, part_literal, unescape};
use super::command::ansi;
use super::tool::invoked;
use super::unindexed::{flag_word, has_letter};
use super::{Lint, Severity};
use crate::ast::{Assign, Command, Word, WordPart};
use crate::walk::Node;
use std::collections::HashSet;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let keyed = keyed_arrays(tree);
    for id in 0..tree.len() {
        let Node::Assign(assign) = tree.node(id) else {
            continue;
        };
        let Some(name) = assign_name(assign) else {
            continue;
        };
        if assign.array.is_some() && assign.index.is_none() && keyed.contains(name) {
            unkeyed(lint, id);
        }
        let Some((value_id, value)) = tree.words(id).last().filter(|_| assign.value.is_some())
        else {
            continue;
        };
        if name == "IFS" && assign.index.is_none() && separates_letters(value) {
            lint.at(
                2141,
                Severity::Warning,
                value_id,
                "This value holds the letters or the backslash itself. Use `$'\\n'` for a newline.",
            );
        }
        if name == "PS1" && open_escape(value) {
            lint.at(
                2025,
                Severity::Info,
                value_id,
                "Put the escape codes of the prompt between `\\[` and `\\]`, or the line width is wrong.",
            );
        }
    }
}

fn separates_letters(word: &Word) -> bool {
    word.parts
        .iter()
        .map(|part| match part {
            WordPart::Single(single) if single.dollar => Some(ansi(&single.value)),
            part => part_literal(part, false),
        })
        .collect::<Option<String>>()
        .is_some_and(|text| text.contains(['\\', 'n', 't']))
}

fn open_escape(word: &Word) -> bool {
    let mut text = String::new();
    for part in &word.parts {
        match part {
            WordPart::Double(double) => {
                for part in &double.parts {
                    if let WordPart::Lit(lit) = part {
                        text.push_str(&unescape(&lit.value, true));
                    }
                }
            }
            part => text.extend(part_literal(part, false)),
        }
    }
    text.split('\n').any(|line| {
        let enclosed = line
            .split_once("\\[")
            .and_then(|(before, rest)| Some((before, rest.rsplit_once("\\]")?.1)));
        match enclosed {
            Some((before, after)) => has_escape_code(before) || has_escape_code(after),
            None => has_escape_code(line),
        }
    })
}

fn has_escape_code(text: &str) -> bool {
    ["\\e", "\\033", "\\x1b", "\\x1B"]
        .iter()
        .any(|code| text.contains(code))
}

fn keyed_arrays(tree: &Tree<'_>) -> HashSet<String> {
    let mut names = HashSet::new();
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Command(Command::Decl(decl)) => {
                if declares(&decl.variant.value)
                    && has_letter(decl.args.iter().filter_map(flag_word), &['A'])
                {
                    names.extend(decl.args.iter().filter_map(declared_name));
                }
            }
            Node::Command(Command::Call(call)) => {
                let skip = invoked(&call.args).unwrap_or_default();
                let mut words = call.args.iter().skip(skip);
                if words
                    .next()
                    .and_then(literal)
                    .is_some_and(|name| declares(&name))
                    && has_letter(words.clone(), &['A'])
                {
                    names.extend(words.filter_map(literal));
                }
            }
            _ => {}
        }
    }
    names
}

fn declares(name: &str) -> bool {
    matches!(name, "declare" | "typeset" | "local")
}

fn declared_name(assign: &Assign) -> Option<String> {
    if assign.naked && assign.index.is_some() {
        return None;
    }
    assign_name(assign).map(str::to_owned).or_else(|| {
        assign
            .value
            .as_ref()
            .filter(|_| assign.naked)
            .and_then(literal)
    })
}

fn unkeyed(lint: &mut Lint<'_, '_>, id: Id) {
    let tree = lint.tree;
    let Some(array) = tree
        .children(id)
        .find(|id| matches!(tree.node(*id), Node::Array(_)))
    else {
        return;
    };
    let mut last = tree.span(array).0 + 1;
    let mut depth = 0_usize;
    for element in tree.children(array) {
        let (start, stop) = tree.span(element);
        let start = tree
            .words(element)
            .next()
            .map_or(start, |(word, _)| tree.span(word).0);
        for c in tree.src.get(last..start).unwrap_or_default().chars() {
            match c {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        last = stop;
        if depth == 0
            && matches!(tree.node(element), Node::Elem(elem) if elem.index.is_none())
            && let Some((word_id, word)) = tree.words(element).next()
            && !spaced_equals(word)
        {
            lint.at(
                2190,
                Severity::Warning,
                word_id,
                "This element of a keyed array has no key. Write it as `[key]=value`.",
            );
        }
    }
}

fn spaced_equals(word: &Word) -> bool {
    word.parts
        .iter()
        .find_map(|part| match part {
            WordPart::Lit(lit) if lit.value.contains('=') => Some(lit.value.starts_with('=')),
            _ => None,
        })
        .unwrap_or(false)
}
