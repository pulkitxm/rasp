use super::super::context::{Context, context, split_element};
use super::super::flow::CLEAN;
use super::super::tree::{Id, Tree};
use super::super::words::{is_field, is_name, literal, param_name, plain_command};
use super::wording::Enabled;
use super::{Lint, Severity};
use crate::ast::{Command, ParamExp, ParamPrefix, WordPart};
use crate::lint::fix::Edit;
use crate::token::Token;
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    let safe = Enabled::of(lint).has("quote-safe-variables");
    for id in 0..tree.len() {
        if let Node::Part(WordPart::Param(param)) = tree.node(id) {
            let context = context(tree, lint.shell, id);
            let split = matches!(context, Context::Argument | Context::Redirect)
                || context == Context::Element && split_element(tree, lint.shell, id);
            let text = tree.text(tree.span(id));
            let indirect = text.starts_with("${$") && text != "${$}";
            if split
                && !indirect
                && splits(tree, param)
                && !assigned_name(tree, id, param)
                && (lint.flow.value(id) != CLEAN || safe && named(param))
            {
                let clean = lint.flow.value(id) == CLEAN;
                let (code, message) = if clean {
                    (2248, "Quote this expansion, although its value looks safe.")
                } else if default_assignment(tree, id, param) {
                    (
                        2223,
                        "Quote this assignment of a default, or its value is expanded as a pattern.",
                    )
                } else {
                    (
                        2086,
                        "Quote this expansion, or its value is split into words and expanded as a pattern.",
                    )
                };
                let fix = if code == 2223 {
                    Vec::new()
                } else {
                    Edit::quote(tree.span(id), lint.depth(id))
                };
                lint.fixable(
                    code,
                    if clean {
                        Severity::Style
                    } else {
                        Severity::Info
                    },
                    tree.span(id),
                    message,
                    fix,
                );
            }
        }
    }
}

fn named(param: &ParamExp) -> bool {
    param_name(param).is_some_and(is_name)
}

pub(super) fn assigned_name(tree: &Tree<'_>, id: Id, param: &ParamExp) -> bool {
    let Some(word) = tree.parent(id) else {
        return false;
    };
    let Node::Word(parts) = tree.node(word) else {
        return false;
    };
    let [WordPart::Param(first), WordPart::Lit(next), ..] = parts.parts.as_slice() else {
        return false;
    };
    let Some(call) = tree.parent(word) else {
        return false;
    };
    std::ptr::eq(std::ptr::from_ref(first.as_ref()), param)
        && next.value.starts_with('=')
        && matches!(tree.node(call), Node::Command(Command::Call(_)))
        && tree.words(call).next().is_some_and(|(id, _)| id == word)
}

fn splits(tree: &Tree<'_>, param: &ParamExp) -> bool {
    let name = param.param.as_ref().map_or("", |lit| lit.value.as_str());
    if name == "@"
        || super::expand::array::every_element(tree, param)
        || param.prefix == ParamPrefix::Length
    {
        return false;
    }
    if let Some(exp) = &param.exp
        && matches!(exp.op, Token::Plus | Token::ColPlus)
        && !is_field(param)
    {
        return false;
    }
    true
}

fn default_assignment(tree: &Tree<'_>, id: Id, param: &ParamExp) -> bool {
    let assigns = param.index.is_none()
        && !is_field(param)
        && param
            .exp
            .as_ref()
            .is_some_and(|exp| matches!(exp.op, Token::Assgn | Token::ColAssgn));
    let holder = tree
        .ancestors(id)
        .find(|id| !matches!(tree.node(*id), Node::Word(_) | Node::Part(_)));
    let Some(Node::Command(Command::Call(call))) = holder.map(|id| tree.node(id)) else {
        return false;
    };
    let source = tree.text(tree.span(id));
    let head = source.split('=').next().unwrap_or_default();
    assigns
        && !head.contains(['.', '('])
        && call
            .args
            .iter()
            .filter_map(literal)
            .find(|name| !plain_command(name))
            .is_some_and(|name| {
                name.rsplit_once('/')
                    .map_or(name.as_str(), |(_, name)| name)
                    == ":"
            })
}
