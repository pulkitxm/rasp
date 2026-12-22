use crate::alignment::correct;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::end_alignment::{assignment_base, start_line_range};
use crate::kind::Kind;
use crate::source::{Range, is_space};
use crate::util::column_offset_between;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Csend,
        Kind::Case,
        Kind::Rescue,
        Kind::CaseMatch,
        Kind::If,
        Kind::AndAsgn,
        Kind::Send,
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Cvasgn,
        Kind::Gvasgn,
        Kind::Masgn,
        Kind::Casgn,
        Kind::OpAsgn,
        Kind::OrAsgn,
    ],
    autocorrect: true,
    make: |_| Box::new(ElseAlignment),
    ..CopDef::new("Layout/ElseAlignment")
};

struct ElseAlignment;

fn check<'a>(cx: &Cx<'a>, base: Option<Range<'a>>, else_range: Range<'a>) {
    let Some(base) = base.filter(|_| else_range.begins_its_line()) else {
        return;
    };
    let delta = column_offset_between(base, else_range);
    if delta == 0 {
        return;
    }
    let message = format!(
        "Align `{}` with `{}`.",
        else_range.source(),
        base.source().split(is_space).next().unwrap_or_default()
    );
    cx.add(else_range, message, |fix| {
        correct(cx, fix, else_range, delta);
    });
}

fn check_if<'a>(cx: &Cx<'a>, node: Node<'a>, base: Option<Node<'a>>) {
    let Some(else_range) = node.loc_else().filter(|range| range.begins_its_line()) else {
        return;
    };
    if cx.is_ignored_node(node) {
        return;
    }
    let base_range = base.map(Node::range).or_else(|| {
        std::iter::once(node)
            .chain(node.ancestors())
            .find(|parent| parent.is_if() || parent.is_unless())?
            .loc_keyword()
    });
    check(cx, base_range, else_range);
    if let Some(branch) = node.else_branch().filter(|branch| branch.is_elsif()) {
        check_nested(cx, branch, base);
    }
}

fn check_nested<'a>(cx: &Cx<'a>, node: Node<'a>, base: Option<Node<'a>>) {
    check_if(cx, node, base);
    cx.ignore_node(node);
}

fn rescue_base(node: Node<'_>) -> Option<Range<'_>> {
    let mut parent = node.parent()?;
    if parent.is(Kind::Ensure) {
        parent = parent.parent()?;
    }
    match parent.kind() {
        Kind::Def | Kind::Defs => match parent.parent().filter(|n| n.is(Kind::Send)) {
            Some(modifier) => modifier.loc_selector(),
            None => parent.loc_keyword(),
        },
        Kind::Kwbegin => parent.loc_begin(),
        Kind::Block | Kind::Numblock | Kind::Itblock => Some(start_line_range(parent)),
        Kind::Class | Kind::Module | Kind::Sclass => parent.loc_keyword(),
        _ => node.loc_keyword(),
    }
}

impl<'a> Cop<'a> for ElseAlignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        match node.kind() {
            Kind::If => check_if(cx, node, None),
            Kind::Rescue => {
                if let Some(else_range) = node.loc_else() {
                    check(cx, rescue_base(node), else_range);
                }
            }
            Kind::Case | Kind::CaseMatch => {
                if let Some(else_range) = node.loc_else() {
                    let last = node.when_branches().last().copied();
                    check(cx, last.and_then(Node::loc_keyword), else_range);
                }
            }
            _ => {
                if let Some((rhs, base)) = assignment_base(cx, node)
                    && rhs.is(Kind::If)
                {
                    check_nested(cx, rhs, Some(base));
                }
            }
        }
    }
}
