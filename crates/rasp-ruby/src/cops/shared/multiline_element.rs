use crate::alignment::{Target, correct};
use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;
use crate::source::{Range, RubyStr};
use crate::util::signed;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BaseKind {
    LeftBrace,
    AfterParenthesis,
    ParentHashKey,
    LineStart,
}

#[derive(Clone, Copy, Debug)]
pub struct Element {
    pub align_style: &'static str,
    pub place: &'static str,
    pub brace: &'static str,
    pub full_brace: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct Opening<'a> {
    pub brace: Range<'a>,
    pub parenthesis: Option<Range<'a>>,
}

pub fn each_argument_node<'a>(
    cx: &Cx<'a>,
    node: Node<'a>,
    kind: Kind,
    mut visit: impl FnMut(Node<'a>, Opening<'a>),
) {
    let Some(parenthesis) = node.loc_begin() else {
        return;
    };
    let mut stack = node.arguments();
    stack.reverse();
    while let Some(current) = stack.pop() {
        if current.is(kind)
            && let Some(brace) = current.loc_begin()
            && brace.same_line(parenthesis)
        {
            let parenthesis = Some(parenthesis);
            visit(current, Opening { brace, parenthesis });
            cx.ignore_node(current);
        }
        if !current.is(Kind::Send) {
            stack.extend(current.child_nodes().rev());
        }
    }
}

fn parent_pair<'a>(brace: Range<'a>, first: Node<'a>) -> Option<Node<'a>> {
    let literal = first.parent().filter(|n| n.loc_begin() == Some(brace))?;
    let pair = literal.parent().filter(|n| n.is(Kind::Pair))?;
    let next = pair.right_sibling().node()?;
    let is_key_line = pair.key()?.first_line() == pair.value()?.first_line();
    (is_key_line && pair.last_line() < next.first_line()).then_some(pair)
}

impl Element {
    #[must_use]
    pub fn indent_base<'a>(
        &self,
        cx: &Cx<'a>,
        opening: Opening<'a>,
        first: Option<Node<'a>>,
    ) -> (usize, BaseKind) {
        let brace = opening.brace;
        if cx.is_style(self.align_style) {
            return (brace.column(), BaseKind::LeftBrace);
        }
        if let Some(pair) = first.and_then(|first| parent_pair(brace, first)) {
            return (pair.column(), BaseKind::ParentHashKey);
        }
        match opening.parenthesis {
            Some(parenthesis) if cx.is_style("special_inside_parentheses") => {
                (parenthesis.column() + 1, BaseKind::AfterParenthesis)
            }
            _ => (brace.source_line().indentation(), BaseKind::LineStart),
        }
    }

    pub fn check_first<'a>(
        &self,
        cx: &Cx<'a>,
        first: Node<'a>,
        opening: Opening<'a>,
        offset: usize,
        target: Target<'a>,
    ) {
        let (base, kind) = self.indent_base(cx, opening, Some(first));
        let width = cx.indentation_width();
        let delta = signed(base + width + offset) - signed(first.column());
        if delta == 0 {
            return;
        }
        let relative = match kind {
            BaseKind::LeftBrace => format!("the position of the opening {}", self.brace),
            BaseKind::AfterParenthesis => {
                "the first position after the preceding left parenthesis".to_owned()
            }
            BaseKind::ParentHashKey => "the parent hash key".to_owned(),
            BaseKind::LineStart => {
                format!(
                    "the start of the line where the left {} is",
                    self.full_brace
                )
            }
        };
        let message = format!(
            "Use {width} spaces for indentation in {}, relative to {relative}.",
            self.place
        );
        cx.add(first, message, |fix| correct(cx, fix, target, delta));
    }

    pub fn check_right<'a>(
        &self,
        cx: &Cx<'a>,
        right: Range<'a>,
        opening: Opening<'a>,
        first: Option<Node<'a>>,
    ) {
        let (base, kind) = self.indent_base(cx, opening, first);
        let delta = signed(base) - signed(right.column());
        if delta == 0 || !right.begins_its_line() {
            return;
        }
        let brace = self.brace;
        let same_as = match kind {
            BaseKind::LeftBrace => format!("left {brace}"),
            BaseKind::AfterParenthesis => {
                "first position after the preceding left parenthesis".to_owned()
            }
            BaseKind::ParentHashKey => "parent hash key".to_owned(),
            BaseKind::LineStart => format!("start of the line where the left {brace} is"),
        };
        let message = format!("Indent the right {brace} the same as the {same_as}.");
        cx.add(right, message, |fix| correct(cx, fix, right, delta));
    }
}
