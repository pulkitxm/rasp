use std::collections::BTreeMap;

use super::super::depth::in_brackets;
use super::super::tree::{Id, Tree};
use super::super::words::{assign_name, param_name, unescape};
use super::commands::Cmd;
use super::pipes::pipeline;
use super::{Lint, Severity};
use crate::ast::{Command, Redirect, Stmt, Word, WordPart};
use crate::token::Token;
use crate::walk::Node;

const SAFE: &[&str] = &["echo", "mapfile", "printf", "sponge"];

pub(super) fn check(lint: &mut Lint<'_, '_>, id: Id) {
    let Node::Stmt(stmt) = lint.tree.node(id) else {
        return;
    };
    order(lint, id, stmt);
    both_ways(lint, id);
}

fn is_file(op: Token) -> bool {
    writes(op) || op == Token::RdrIn
}

const fn writes(op: Token) -> bool {
    matches!(
        op,
        Token::RdrOut | Token::AppOut | Token::RdrAll | Token::AppAll
    )
}

fn redirects<'a>(tree: &Tree<'a>, stage: Id) -> Vec<(Id, &'a Redirect)> {
    let body = tree
        .children(stage)
        .find(|id| matches!(tree.node(*id), Node::Command(Command::Func(_))))
        .and_then(|id| {
            tree.children(id)
                .find(|id| matches!(tree.node(*id), Node::Stmt(_)))
        });
    tree.children(body.unwrap_or(stage))
        .filter_map(|id| match tree.node(id) {
            Node::Redirect(redir) => {
                let word = tree
                    .children(id)
                    .find(|id| matches!(tree.node(*id), Node::Word(_)))?;
                Some((word, redir))
            }
            _ => None,
        })
        .collect()
}

fn order(lint: &mut Lint<'_, '_>, id: Id, stmt: &Stmt) {
    let [first, second] = stmt.redirs.as_slice() else {
        return;
    };
    let copies = first.op == Token::DplOut
        && first.fd.as_ref().is_some_and(|fd| fd.value == "2")
        && first.word.lit().as_deref() == Some("1");
    if !copies || !writes(second.op) || captured(lint.tree, id) {
        return;
    }
    let span = (
        first.pos().offset() as usize,
        first.word.end().offset() as usize,
    );
    lint.span(
        2069,
        Severity::Warning,
        span,
        "Put `2>&1` last to redirect both outputs.",
    );
}

fn captured(tree: &Tree<'_>, id: Id) -> bool {
    let mut inner = id;
    for id in tree.ancestors(id) {
        match tree.node(id) {
            Node::Part(WordPart::Cmd(_) | WordPart::Proc(_)) => return true,
            Node::Command(Command::Binary(binary))
                if matches!(binary.op, Token::Or | Token::OrAnd) && inner == id + 1 =>
            {
                return true;
            }
            _ => {}
        }
        inner = id;
    }
    false
}

fn key(tree: &Tree<'_>, word: &Word) -> Option<String> {
    let text = match word.parts.as_slice() {
        [WordPart::Lit(lit)] => unescape(&lit.value, false).into_owned(),
        _ => tree
            .src
            .get(word.pos().offset() as usize..word.end().offset() as usize)?
            .trim_end_matches('\r')
            .to_owned(),
    };
    let device = text.trim_start_matches(['"', '\'']).starts_with("/dev/");
    (!device && !text.is_empty()).then_some(text)
}

fn harmless(tree: &Tree<'_>, id: Id) -> bool {
    let called = |id: &Id| {
        matches!(
            tree.node(*id),
            Node::Command(Command::Call(_) | Command::Decl(_))
        )
    };
    std::iter::once(id)
        .chain(tree.ancestors(id))
        .find_map(|id| match tree.node(id) {
            Node::Stmt(_) => tree.children(id).find(called),
            _ => Some(id).filter(called),
        })
        .and_then(|id| Cmd::new(tree, id).name)
        .is_some_and(|name| SAFE.contains(&name.rsplit('/').next().unwrap_or_default()))
}

struct Target {
    op: Token,
    ids: Vec<Id>,
    hits: Vec<Id>,
}

fn both_ways(lint: &mut Lint<'_, '_>, root: Id) {
    let tree = lint.tree;
    let inner = tree.parent(root).is_some_and(|id| {
        matches!(tree.node(id), Node::Command(Command::Binary(binary))
            if matches!(binary.op, Token::Or | Token::OrAnd))
            || matches!(tree.node(id), Node::Command(Command::Coproc(_)))
    });
    if inner {
        return;
    }
    let stages = tree
        .children(root)
        .find_map(|id| pipeline(tree, id))
        .unwrap_or_else(|| vec![root]);
    let mut targets: BTreeMap<String, Vec<Target>> = BTreeMap::new();
    for stage in stages.iter().filter(|stage| !harmless(tree, **stage)) {
        for (id, redir) in redirects(tree, *stage) {
            if is_file(redir.op)
                && !tree.parent(id).is_some_and(|id| in_brackets(tree, id))
                && let Some(name) = key(tree, &redir.word)
            {
                let known = targets.entry(name).or_default();
                match known.iter_mut().find(|target| target.op == redir.op) {
                    Some(target) => target.ids.push(id),
                    None => known.push(Target {
                        op: redir.op,
                        ids: vec![id],
                        hits: Vec::new(),
                    }),
                }
            }
        }
    }
    if targets.is_empty() {
        return;
    }
    let mut found = Vec::new();
    for id in tree.within(root) {
        if matches!(tree.node(id), Node::Word(_)) {
            for span in items(tree, id) {
                if let Some(targets) = targets.get_mut(tree.text(span)) {
                    found.extend(clashes(tree, id, targets).then_some(span));
                }
            }
        }
        if let Node::Part(WordPart::Param(param)) = tree.node(id)
            && param.simple()
            && let Some(name) = param_name(param).filter(|name| !matches!(*name, "?" | "*"))
            && let Some(targets) = targets.get_mut(name)
            && clashes(tree, id, targets)
        {
            let (start, stop) = tree.span(id);
            let start = start + if param.short { 1 } else { 2 };
            found.push((start, stop.min(start + name.len())));
        }
        let text = match tree.node(id) {
            Node::Word(word) => key(tree, word),
            Node::Assign(assign) if assign.naked && assign.index.is_none() => {
                assign_name(assign).map(str::to_owned)
            }
            _ => None,
        };
        if let Some(targets) = text.and_then(|text| targets.get_mut(&text)) {
            found.extend(clashes(tree, id, targets).then(|| tree.span(id)));
        }
    }
    for target in targets.values().flatten() {
        let hit = |id: &&Id| target.hits.iter().any(|hit| hit != *id);
        found.extend(target.ids.iter().filter(hit).map(|id| tree.span(*id)));
    }
    found.sort_unstable();
    found.dedup();
    for span in found {
        lint.span(
            2094,
            Severity::Info,
            span,
            "This pipeline reads and writes the same file.",
        );
    }
}

fn items(tree: &Tree<'_>, id: Id) -> Vec<(usize, usize)> {
    let (start, stop) = tree.span(id);
    let text = tree.text((start, stop));
    let mut found = Vec::new();
    if !text.contains('{') || !text.contains(',') {
        return found;
    }
    let mut open: Vec<Vec<(usize, usize)>> = Vec::new();
    let mut from = 0;
    for (at, c) in text.char_indices() {
        let ends = matches!(c, ',' | '}');
        if ends && let Some(group) = open.last_mut() {
            group.push((start + from, start + at));
        }
        match c {
            '{' => open.push(Vec::new()),
            '}' => {
                let group = open.pop().unwrap_or_default();
                if group.len() > 1 {
                    found.extend(group);
                }
            }
            _ => {}
        }
        if ends || c == '{' {
            from = at + 1;
        }
    }
    found.retain(|(from, to)| from < to);
    found
}

fn clashes(tree: &Tree<'_>, id: Id, targets: &mut [Target]) -> bool {
    let mut clash = false;
    for target in targets {
        let others = target.ids.iter().any(|target| *target != id);
        if others && opposed(tree, id, target.op) {
            clash = true;
            if target.hits.len() < 2 && !target.hits.contains(&id) {
                target.hits.push(id);
            }
        }
    }
    clash
}

fn opposed(tree: &Tree<'_>, id: Id, op: Token) -> bool {
    let name = matches!(tree.node(id), Node::Part(WordPart::Param(_)));
    let placed = name || tree.parent(id).is_some_and(|parent| match tree.node(parent) {
        Node::Redirect(other) if other.op == Token::RdrIn => writes(op),
        Node::Redirect(other) if writes(other.op) => op == Token::RdrIn,
        Node::Command(_) | Node::Redirect(_) | Node::List("in") | Node::Test(_) | Node::CaseItem(_) => true,
        Node::Elem(_) => tree.ancestors(id).any(|id| {
            matches!(tree.node(id), Node::Command(Command::Decl(_)))
        }),
        Node::Assign(_) => tree.parent(parent).is_some_and(|id| {
            !matches!(tree.node(id), Node::Command(Command::Call(call)) if call.args.is_empty())
        }),
        _ => false,
    });
    placed && !harmless(tree, id) && !only_assigns(tree, id)
}

fn only_assigns(tree: &Tree<'_>, id: Id) -> bool {
    let stmt = tree
        .ancestors(id)
        .find(|id| matches!(tree.node(*id), Node::Stmt(_)));
    stmt.is_some_and(|id| {
        tree.children(id).any(|id| {
            matches!(tree.node(id), Node::Command(Command::Call(call))
                if call.args.is_empty() && !call.assigns.is_empty())
        })
    })
}
