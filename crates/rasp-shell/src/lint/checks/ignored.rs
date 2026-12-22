use super::super::tree::{Id, Tree};
use super::super::words::literal;
use super::commands::{Cmd, stmt_span};
use super::pipes::{is_pipe, pipeline};
use super::status::has_option;
use super::wording::Enabled;
use super::{Lint, Severity};
use crate::ast::{Command, Word, WordPart};
use crate::token::Token;
use crate::walk::Node;

const SETTINGS: &[&str] = &["declare", "export", "let", "local", "readonly", "typeset"];
const HARMLESS: &[&str] = &["basename", "dirname", "echo", "printf", "set", "shopt"];
const ACCEPTED: &[&str] = &[":", "echo", "true"];

#[derive(Clone, Copy, Default)]
struct State {
    lost: bool,
    accepted: bool,
}

struct Walk<'t, 'a> {
    tree: &'t Tree<'a>,
    states: Vec<State>,
    pipefail: bool,
}

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    if !Enabled::of(lint).has("check-extra-masked-returns") {
        return;
    }
    let tree = lint.tree;
    let mut walk = Walk {
        tree,
        states: vec![State::default(); tree.len()],
        pipefail: has_option(tree, "pipefail"),
    };
    for id in 0..tree.len() {
        walk.enter(id);
        let state = walk.states.get(id).copied().unwrap_or_default();
        if state.lost
            && !state.accepted
            && reports(tree, id)
            && let Some(span) = span(tree, id)
        {
            lint.span(
                2312,
                Severity::Info,
                span,
                "The status of this command is lost. Run it on its own, or add `|| true`.",
            );
        }
    }
}

fn reports(tree: &Tree<'_>, id: Id) -> bool {
    match tree.node(id) {
        Node::Command(Command::Test(_) | Command::Time(_)) => true,
        Node::Command(Command::Call(call)) => !call.args.is_empty() && !named(tree, id, HARMLESS),
        Node::Command(Command::Decl(_)) => fixed(tree, id),
        _ => false,
    }
}

fn has_flags(tree: &Tree<'_>, id: Id) -> bool {
    let rest = tree.text(tree.span(id)).strip_prefix("time");
    rest.is_some_and(|rest| rest.trim_start().starts_with('-'))
}

fn prefixed(tree: &Tree<'_>, id: Id) -> Option<((usize, usize), bool)> {
    if !matches!(tree.node(id), Node::Command(Command::Call(_))) {
        return None;
    }
    let mut words = tree.words(id).map(|(id, _)| tree.span(id));
    let name = words.next()?;
    if !matches!(tree.text(name), "time" | "\\time") {
        return None;
    }
    let dashed = |span: &(usize, usize)| tree.text(*span).starts_with('-');
    let words: Vec<_> = words.collect();
    let flags = words.iter().take_while(|span| dashed(span)).count();
    let (start, _) = *words.get(flags)?;
    let (_, stop) = *words.last()?;
    Some(((start, stop), flags > 0))
}

fn timed(tree: &Tree<'_>, id: Id) -> Option<usize> {
    let (start, _) = tree.span(id);
    let mut stmt = tree.parent(id)?;
    let mut above = tree.parent(stmt)?;
    while above + 1 == stmt && matches!(tree.node(above), Node::Command(cmd) if is_pipe(cmd)) {
        stmt = tree.parent(above)?;
        above = tree.parent(stmt)?;
    }
    if !matches!(tree.node(above), Node::Command(Command::Time(_)))
        || !tree.text(tree.span(id)).starts_with('-')
    {
        return Some(start);
    }
    tree.words(id)
        .map(|(id, _)| tree.span(id))
        .find(|span| !tree.text(*span).starts_with('-'))
        .map(|(start, _)| start)
}

fn fixed(tree: &Tree<'_>, id: Id) -> bool {
    let Node::Command(Command::Decl(cmd)) = tree.node(id) else {
        return false;
    };
    cmd.variant.value == "local"
        && cmd.args.iter().any(|arg| {
            arg.naked
                && arg
                    .value
                    .as_ref()
                    .and_then(literal)
                    .is_some_and(|flag| flag.starts_with('-') && flag.contains('r'))
        })
}

fn span(tree: &Tree<'_>, id: Id) -> Option<(usize, usize)> {
    if let Some(((start, stop), _)) = prefixed(tree, id) {
        return Some((start, stop.max(stmt_span(tree, id).1)));
    }
    let first = timed(tree, id)?;
    let (start, stop) = stmt_span(tree, id);
    let start = if first > tree.span(id).0 {
        first
    } else {
        start
    };
    if let Node::Command(Command::Time(_)) = tree.node(id) {
        let inner = tree
            .children(id)
            .find(|id| matches!(tree.node(*id), Node::Stmt(_)))?;
        let first = tree
            .within(inner)
            .find(|id| matches!(tree.node(*id), Node::Command(cmd) if !is_pipe(cmd)))?;
        _ = timed(tree, first)?;
        return Some((start, tree.statement(inner).1));
    }
    Some((start, stop))
}

fn accepts(tree: &Tree<'_>, stmt: Id) -> bool {
    let Node::Stmt(found) = tree.node(stmt) else {
        return false;
    };
    !found.negated
        && !found.background
        && tree.children(stmt).any(|id| {
            matches!(tree.node(id), Node::Command(Command::Call(_))) && named(tree, id, ACCEPTED)
        })
}

fn only_brackets(tree: &Tree<'_>, stmt: Id) -> bool {
    !std::iter::once(stmt)
        .chain(tree.within(stmt))
        .any(|id| match tree.node(id) {
            Node::Command(Command::Call(call)) => {
                !call.assigns.is_empty()
                    || tree
                        .words(id)
                        .next()
                        .is_none_or(|(id, _)| tree.text(tree.span(id)) != "[")
            }
            Node::Stmt(stmt) => stmt.cmd.is_none(),
            Node::Command(Command::Decl(_) | Command::Let(_) | Command::Time(_)) => true,
            _ => false,
        })
}

fn named(tree: &Tree<'_>, id: Id, names: &[&str]) -> bool {
    Cmd::new(tree, id)
        .name
        .and_then(|name| name.rsplit('/').next().map(|name| names.contains(&name)))
        .unwrap_or_default()
}

fn accepted(tree: &Tree<'_>, id: Id) -> bool {
    match tree.node(id) {
        Node::Command(Command::Let(_)) => true,
        Node::Command(Command::Decl(_)) => !fixed(tree, id),
        Node::Command(Command::Call(_)) => named(tree, id, SETTINGS),
        _ => false,
    }
}

fn runs(word: &Word) -> bool {
    let run = |part: &WordPart| matches!(part, WordPart::Cmd(_) | WordPart::Proc(_));
    word.parts.iter().any(|part| match part {
        WordPart::Double(double) => double.parts.iter().any(run),
        part => run(part),
    })
}

impl Walk<'_, '_> {
    fn enter(&mut self, id: Id) {
        let tree = self.tree;
        let Some(parent) = tree.parent(id) else {
            return;
        };
        let mut state = self.states.get(parent).copied().unwrap_or_default();
        state.lost |= self.states.get(id).is_some_and(|state| state.lost);
        match (tree.node(parent), tree.node(id)) {
            (Node::Command(Command::Test(_) | Command::Arithm(_) | Command::Decl(_)), _) => {
                state.lost = true;
            }
            (Node::Command(Command::Call(call)), Node::Word(_)) => {
                state.lost |= tree
                    .words(parent)
                    .next()
                    .is_some_and(|(first, _)| first != id)
                    && !call.args.is_empty();
            }
            (Node::Command(Command::Call(call)), Node::Assign(_)) => {
                state.lost |= !call.args.is_empty();
            }
            (Node::Command(Command::Time(_)), _) => state.lost |= has_flags(tree, parent),
            (Node::Stmt(_), Node::Redirect(redir)) => {
                state.lost |= redir.op == Token::WordHdoc || redir.hdoc.is_some();
                state.accepted |= runs(&redir.word) && self.sets(parent);
            }
            _ => {}
        }
        match tree.node(id) {
            Node::Part(WordPart::Proc(_)) => state.lost = true,
            Node::Command(cmd) if is_pipe(cmd) && !self.pipefail => self.stages(id),
            Node::Command(Command::Binary(binary)) if binary.op == Token::OrOr => {
                state.accepted |= accepts(tree, tree.after(id + 1));
            }
            Node::Command(Command::Let(_) | Command::Decl(_)) => {
                state.accepted |= accepted(tree, id);
            }
            Node::Command(Command::Call(call)) => {
                if call.args.is_empty() {
                    self.replaced(id);
                } else if let Some((word, _)) = tree.words(id).next() {
                    self.replaced(word);
                }
                state.accepted |= accepted(tree, id);
                state.lost |= prefixed(tree, id).is_some_and(|(_, flags)| flags);
            }
            Node::Redirect(_) => self.replaced(id),
            Node::Word(_)
                if matches!(
                    tree.node(parent),
                    Node::Command(Command::Case(_)) | Node::CaseItem(_) | Node::List("in")
                ) =>
            {
                self.replaced(id);
            }
            _ => {}
        }
        if let Some(found) = self.states.get_mut(id) {
            *found = state;
        }
    }

    fn sets(&self, stmt: Id) -> bool {
        let tree = self.tree;
        tree.children(stmt)
            .find(|id| matches!(tree.node(*id), Node::Command(_)))
            .is_some_and(|id| accepted(tree, id))
    }

    fn stages(&mut self, id: Id) {
        let tree = self.tree;
        let mut found = pipeline(tree, id).unwrap_or_default();
        found.retain(|stmt| !only_brackets(tree, *stmt));
        _ = found.pop();
        self.lose(&found);
    }

    fn replaced(&mut self, scope: Id) {
        let tree = self.tree;
        let range = tree.within(scope);
        let mut id = range.start;
        let mut last: Vec<Id> = Vec::new();
        while id < range.end {
            let next = tree.after(id);
            match tree.node(id) {
                Node::Part(WordPart::Cmd(_)) => {
                    self.lose(&last);
                    last = vec![id];
                    id = next;
                }
                Node::Part(WordPart::Arithm(_)) => {
                    let inner: Vec<Id> = (id..next)
                        .filter(|id| matches!(tree.node(*id), Node::Part(WordPart::Cmd(_))))
                        .collect();
                    if !inner.is_empty() {
                        self.lose(&last);
                        last = inner;
                    }
                    id = next;
                }
                Node::Part(WordPart::Proc(_)) => {
                    self.lose(&last);
                    last.clear();
                    id = next;
                }
                Node::Arithm(_)
                    if tree
                        .parent(id)
                        .is_some_and(|id| matches!(tree.node(id), Node::Assign(_))) =>
                {
                    id = next;
                }
                _ => id += 1,
            }
        }
    }

    fn lose(&mut self, ids: &[Id]) {
        for id in ids {
            if let Some(state) = self.states.get_mut(*id) {
                state.lost = true;
            }
        }
    }
}
