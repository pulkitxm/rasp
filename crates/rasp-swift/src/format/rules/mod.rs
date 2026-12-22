use super::context::Context;
use crate::syntax::{Syntax, SyntaxRewriter};

pub trait FormatRule<'a> {
    const NAME: &'static str;

    fn new(context: &'a Context<'a>) -> Self;

    fn context(&self) -> &'a Context<'a>;

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a>
    where
        Self: Sized,
    {
        self.visit_children(node)
    }
}

impl<'a, T: FormatRule<'a>> SyntaxRewriter<'a> for T {
    fn visit(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        if self.context().should_format(Self::NAME, node) {
            self.visit_node(node)
        } else {
            node
        }
    }
}

pub fn rewrite<'a>(_context: &'a Context<'a>, node: Syntax<'a>) -> Syntax<'a> {
    node
}
