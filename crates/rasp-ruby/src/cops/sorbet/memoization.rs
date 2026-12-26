use crate::ast::Node;
use crate::kind::Kind;

crate::patterns! {
    DECLARATION = r"(ivasgn _ (send $(const {nil? cbase} :T) :let $_ (send (const {nil? cbase} :T) :nilable $_)))";
}

pub(super) struct Memoization<'a> {
    pub(super) name: &'a str,
    pub(super) declaration: Node<'a>,
    pub(super) library: Node<'a>,
    pub(super) value: Node<'a>,
    pub(super) kind: Node<'a>,
    pub(super) assignment: Node<'a>,
}

pub(super) fn memoization(statements: Node<'_>) -> Option<Memoization<'_>> {
    let assignment = statements.last_child().node()?;
    let declaration = assignment.left_sibling().node()?;
    if !assignment.is(Kind::OrAsgn) || !declaration.is(Kind::Ivasgn) {
        return None;
    }
    let found = DECLARATION.captures(declaration)?;
    let name = declaration.sym(0)?;
    let target = assignment
        .node(0)
        .filter(|target| target.is(Kind::Ivasgn))?;
    (target.sym(0) == Some(name)).then_some(Memoization {
        name,
        declaration,
        library: found[0].node()?,
        value: found[1].node()?,
        kind: found[2].node()?,
        assignment,
    })
}
