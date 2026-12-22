use super::super::super::tree::{Id, Tree};
use super::super::super::words::part_literal;
use super::array::every_element;
use super::flat::{Unit, expands_to_files, flat};
use super::{Lint, Severity, continues, mark};
use crate::ast::{Command, Loop, ParamPrefix, Word, WordPart};
use crate::walk::Node;

enum Item {
    Single,
    Whole,
    Once,
    Many,
    Commas,
}

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        if let Node::Command(Command::For(cmd)) = tree.node(id)
            && !cmd.select
            && let Loop::Words(iter) = &cmd.header
            && let [word] = iter.items.as_slice()
            && let Some(word_id) = only_word(tree, id)
        {
            one_item(lint, word_id, word);
        }
    }
}

fn only_word(tree: &Tree<'_>, id: Id) -> Option<Id> {
    let list = tree
        .children(id)
        .find(|id| matches!(tree.node(*id), Node::List("in")))?;
    tree.words(list).next().map(|(id, _)| id)
}

fn one_item(lint: &mut Lint<'_, '_>, id: Id, word: &Word) {
    let (code, severity, message) = match item(lint.tree, id, word) {
        Item::Single => (
            2041,
            Severity::Warning,
            "This loop runs once with this text. To loop over the output of a command, use `$(...)`.",
        ),
        Item::Whole => (
            2066,
            Severity::Error,
            "Double quotes make this one item, so the loop runs only once.",
        ),
        Item::Once => (
            2043,
            Severity::Warning,
            "This loop runs only once, because the list has one fixed item.",
        ),
        Item::Commas => (
            2042,
            Severity::Warning,
            "Commas do not separate the items of a loop. Use spaces.",
        ),
        Item::Many => return,
    };
    mark(lint, code, severity, id, message);
}

fn item(tree: &Tree<'_>, id: Id, word: &Word) -> Item {
    let parts = word.parts.as_slice();
    if parts.iter().any(|part| several(tree, part)) || expands_to_files(word) {
        return Item::Many;
    }
    let units = flat(word);
    let comma = units
        .iter()
        .any(|unit| matches!(unit, Unit::Char(',') | Unit::Escaped(',')));
    let text = parts.iter().all(|part| matches!(part, WordPart::Lit(_)));
    if comma && text {
        return Item::Commas;
    }
    if continues(tree, id) {
        return Item::Once;
    }
    match parts {
        [WordPart::Single(single)] if !single.dollar => Item::Single,
        [WordPart::Double(double)] if !double.dollar => {
            let expands = double.parts.iter().any(expansion);
            let pattern = double
                .parts
                .iter()
                .map(|part| part_literal(part, true))
                .collect::<Option<String>>()
                .is_some_and(|text| text.contains('*'));
            if expands || pattern {
                Item::Whole
            } else {
                Item::Once
            }
        }
        _ => Item::Once,
    }
}

const fn expansion(part: &WordPart) -> bool {
    matches!(part, WordPart::Param(_) | WordPart::Cmd(_))
}

pub(super) fn several(tree: &Tree<'_>, part: &WordPart) -> bool {
    match part {
        WordPart::Param(_) | WordPart::Cmd(_) => true,
        WordPart::Double(double) if !double.dollar => double.parts.iter().any(|part| {
            matches!(
                part,
                WordPart::Param(param)
                    if every_element(tree, param) || param.names.is_some() || param.prefix == ParamPrefix::Excl
            )
        }),
        _ => false,
    }
}
