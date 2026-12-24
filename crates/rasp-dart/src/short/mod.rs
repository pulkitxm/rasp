mod arena;
mod arguments;
mod builder;
mod call_chain;
mod collections;
mod comment;
mod constraints;
mod cost;
mod declarations;
mod expressions;
mod ext;
mod functions;
mod indent;
mod patterns;
mod queue;
mod rule;
mod splitter;
mod statements;
mod visitor;
mod writer;

use crate::ast::{Ast, NodeId};
use crate::{Options, Result};

pub(crate) fn format(
    ast: &Ast,
    node: NodeId,
    options: &Options,
    line_ending: &str,
    statement: bool,
) -> Result<String> {
    visitor::Visitor::new(ast, options).run(node, line_ending, !statement)
}
