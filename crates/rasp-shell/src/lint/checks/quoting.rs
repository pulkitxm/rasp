use super::super::context::{Context, context};
use super::super::flow::CLEAN;
use super::super::flow::plain;
use super::super::tree::{Id, Tree};
use super::super::words::command_name;
use super::{Lint, Severity};
use crate::ast::{ArithmExpr, ParamExp, ParamPrefix, WordPart};
use crate::token::Token;
use crate::walk::Node;

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let tree = lint.tree;
    for id in 0..tree.len() {
        if let Node::Part(WordPart::Param(param)) = tree.node(id) {
            let context = context(tree, lint.shell, id);
            if matches!(context, Context::Argument | Context::Redirect)
                && splits(param)
                && !default_assignment(tree, id, param)
                && lint.flow.value(id) != CLEAN
            {
                lint.at(
                    2086,
                    Severity::Info,
                    id,
                    "Quote this expansion, or its value is split into words and expanded as a pattern.",
                );
            }
        }
    }
}

fn splits(param: &ParamExp) -> bool {
    let name = param.param.as_ref().map_or("", |lit| lit.value.as_str());
    if name == "@"
        || all_elements(param)
        || param.prefix == ParamPrefix::Length
        || param.names.is_some()
    {
        return false;
    }
    if let Some(exp) = &param.exp
        && matches!(exp.op, Token::Plus | Token::ColPlus)
    {
        return false;
    }
    true
}

fn default_assignment(tree: &Tree<'_>, id: Id, param: &ParamExp) -> bool {
    param
        .exp
        .as_ref()
        .is_some_and(|exp| matches!(exp.op, Token::Assgn | Token::ColAssgn))
        && tree
            .ancestors(id)
            .find_map(|id| match tree.node(id) {
                Node::Command(cmd) => Some(cmd),
                _ => None,
            })
            .and_then(command_name)
            .is_some_and(|name| name == ":")
}

fn all_elements(param: &ParamExp) -> bool {
    matches!(&param.index, Some(ArithmExpr::Word(word)) if plain(word) == Some("@"))
}
