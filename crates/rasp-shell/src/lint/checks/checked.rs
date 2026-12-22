use std::collections::HashSet;

use super::super::flow::func_names;
use super::super::shell::Shell;
use super::super::tree::{Id, Tree};
use super::commands::{Cmd, word_span};
use super::status::{has_option, sets_errexit, stops_on_error};
use super::wording::Enabled;
use super::{Lint, Severity};
use crate::ast::{Command, WordPart};
use crate::token::Token;
use crate::walk::Node;

const PLACES: [&str; 6] = [
    "`&&`",
    "`||`",
    "`!`",
    "an `if` condition",
    "a `while` condition",
    "an `until` condition",
];
const AND: u8 = 1;
const OR: u8 = 2;
const NOT: u8 = 4;
const IF: u8 = 8;
const WHILE: u8 = 16;
const UNTIL: u8 = 32;

#[derive(Clone, Copy, Default)]
struct State {
    places: u8,
    replaced: bool,
}

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    if !Enabled::of(lint).has("check-set-e-suppressed") || !stops_on_error(tree) {
        return;
    }
    let mut names: HashSet<&str> = HashSet::new();
    let mut guarded: HashSet<Id> = HashSet::new();
    for id in 0..tree.len() {
        match tree.node(id) {
            Node::Command(Command::Func(func)) => names.extend(func_names(func)),
            Node::Command(Command::Call(_)) if sets_errexit(&Cmd::new(tree, id)) => {
                let substitutions = tree
                    .ancestors(id)
                    .filter(|id| matches!(tree.node(*id), Node::Part(WordPart::Cmd(_))));
                guarded.extend(substitutions);
            }
            _ => {}
        }
    }
    let drops = matches!(lint.shell, Shell::Bash | Shell::Ksh)
        && !has_option(tree, "inherit_errexit")
        && !has_option(tree, "posix");
    let mut states: Vec<State> = Vec::with_capacity(tree.len());
    for id in 0..tree.len() {
        let above = tree.parent(id);
        let mut state = above
            .and_then(|id| states.get(id))
            .copied()
            .unwrap_or_default();
        state.places |= above.map_or(0, |above| place(tree, above, id));
        if matches!(tree.node(id), Node::Part(WordPart::Cmd(_))) {
            state.replaced = !guarded.contains(&id);
        }
        states.push(state);
        if let Some(word) = called(tree, id, &names) {
            report(lint, word, state, drops);
        }
    }
}

fn place(tree: &Tree<'_>, above: Id, id: Id) -> u8 {
    match tree.node(above) {
        Node::Command(Command::Binary(binary)) if id == above + 1 => match binary.op {
            Token::AndAnd => AND,
            Token::OrOr => OR,
            _ => 0,
        },
        Node::Stmt(stmt) if stmt.negated => NOT,
        Node::Command(Command::If(_)) | Node::List("else")
            if matches!(tree.node(id), Node::List("cond")) =>
        {
            IF
        }
        Node::Command(Command::While(cmd)) if matches!(tree.node(id), Node::List("cond")) => {
            if cmd.until { UNTIL } else { WHILE }
        }
        _ => 0,
    }
}

fn called(tree: &Tree<'_>, id: Id, names: &HashSet<&str>) -> Option<(usize, usize)> {
    let Node::Command(Command::Call(_)) = tree.node(id) else {
        return None;
    };
    let (id, word) = tree.words(id).next()?;
    let [WordPart::Lit(name)] = word.parts.as_slice() else {
        return None;
    };
    let escaped = name.value.starts_with('\\');
    let name = name.value.trim_start_matches('\\');
    let (start, stop) = word_span(tree, id);
    names
        .contains(name)
        .then_some((start + usize::from(escaped), stop))
}

fn report(lint: &mut Lint<'_, '_>, span: (usize, usize), state: State, drops: bool) {
    for (at, place) in PLACES.iter().enumerate() {
        if state.places >> at & 1 == 1 {
            lint.span(
                2310,
                Severity::Info,
                span,
                format!("`set -e` does not stop this function here, because of {place}. Call it on its own."),
            );
        }
    }
    if state.replaced && drops {
        lint.span(
            2311,
            Severity::Info,
            span,
            "`set -e` is off inside `$(...)`. Add `set -e` there, or `shopt -s inherit_errexit`.",
        );
    }
}
