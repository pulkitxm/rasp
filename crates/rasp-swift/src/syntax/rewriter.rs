use super::{Kinds, Syntax};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisitorContinueKind {
    VisitChildren,
    SkipChildren,
}

pub trait SyntaxVisitor<'a> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind;

    fn visit_post(&mut self, _node: Syntax<'a>) {}
}

pub fn walk<'a>(visitor: &mut impl SyntaxVisitor<'a>, node: Syntax<'a>) {
    if visitor.visit(node) == VisitorContinueKind::VisitChildren {
        for child in node.children() {
            walk(visitor, child);
        }
    }
    visitor.visit_post(node);
}

pub trait SyntaxRewriter<'a> {
    const WANTED: Kinds = Kinds::ALL;

    fn visit(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        self.visit_children(node)
    }

    fn visit_children(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let mut layout: Option<Vec<_>> = None;
        for child in node.children_with(Self::WANTED) {
            let rewritten = self.visit(child);
            if !std::ptr::eq(rewritten.raw(), child.raw()) {
                node.arena().set_child(
                    layout.get_or_insert_with(|| node.raw().children().to_vec()),
                    child.index_in_parent(),
                    Some(rewritten.raw()),
                );
            }
        }
        match layout {
            Some(children) => {
                let arena = node.arena();
                arena.root(arena.raw_layout(node.kind(), &children))
            }
            None => node,
        }
    }
}
