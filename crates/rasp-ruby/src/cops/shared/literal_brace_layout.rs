use crate::ast::{LocKey, Node};
use crate::cop::Cx;
use crate::cops::shared::element_line_breaks::heredocs;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::util::{Space, by_whole_lines, with_surrounding_space};

#[derive(Clone, Copy, Debug)]
pub struct Messages {
    pub same_line: &'static str,
    pub new_line: &'static str,
    pub always_new_line: &'static str,
    pub always_same_line: &'static str,
}

#[derive(Clone, Copy)]
struct Literal<'a> {
    node: Node<'a>,
    first: Node<'a>,
    last: Node<'a>,
    begin: Range<'a>,
    end: Range<'a>,
}

impl<'a> Literal<'a> {
    fn new(node: Node<'a>) -> Option<Self> {
        let children = if node.is_call() {
            node.arguments()
        } else {
            node.child_nodes().collect()
        };
        Some(Self {
            node,
            first: *children.first()?,
            last: *children.last()?,
            begin: node.loc_begin()?,
            end: node.loc_end()?,
        })
    }

    fn is_closed_on_last_line(self) -> bool {
        self.end.line() == self.last.last_line()
    }

    fn last_with_comma(self) -> Range<'a> {
        let comma = with_surrounding_space(self.last, Space::RIGHT)
            .end()
            .resize(1);
        if comma.is(",") {
            self.last.range().join(comma)
        } else {
            self.last.range()
        }
    }

    fn needs_new_line(self, cx: &Cx<'a>) -> bool {
        cx.is_line_with_comment(self.last_with_comma().last_line())
            && (self.node.is_chained() || self.node.is_argument())
    }

    fn has_comment_before_end(self, cx: &Cx<'a>) -> bool {
        (self.last.last_line()..self.end.line()).any(|line| cx.is_line_with_comment(line))
    }

    fn is_nested_bracket_to_move(self, nested: Node<'a>, cx: &Cx<'a>) -> bool {
        let same_kind =
            nested.kind() == self.node.kind() || (nested.is_call() && self.node.is_call());
        if !same_kind {
            return false;
        }
        let on_own_line = nested.loc_end().is_some_and(|end| {
            matches!(end.source(), "}" | "]" | ")")
                && end.line() == self.last.last_line()
                && end.begins_its_line()
        });
        on_own_line
            && Self::new(nested).is_some_and(|literal| {
                !literal.needs_new_line(cx) && literal.has_comment_before_end(cx)
            })
    }

    fn correct(self, cx: &Cx<'a>, fix: &mut Corrector<'a>) {
        if self.is_closed_on_last_line() {
            fix.insert_before(self.end, "\n");
            return;
        }
        if self.needs_new_line(cx)
            || self
                .node
                .descendants()
                .any(|nested| self.is_nested_bracket_to_move(nested, cx))
        {
            return;
        }
        let target = self.last_with_comma().end();
        let space = with_surrounding_space(self.end, Space::LEFT.with_continuations());
        fix.remove(space.with_begin(space.begin_pos().max(target.end_pos())));
        if self.has_comment_before_end(cx) {
            let tail = self
                .end
                .with_end(by_whole_lines(self.node, false).end_pos());
            fix.remove(tail);
            fix.insert_before(target, tail.source());
        } else {
            fix.insert_before(target, self.end.source());
        }
        self.move_method_chain(cx, fix, target);
    }

    fn move_method_chain(self, cx: &Cx<'a>, fix: &mut Corrector<'a>, target: Range<'a>) {
        let Some(parent) = self.node.parent().filter(|parent| parent.is_call()) else {
            return;
        };
        if !self.node.is_call() || !self.first.is(Kind::Str) || !self.first.is_heredoc() {
            return;
        }
        let Some(dot) = parent.loc_dot() else {
            cx.abort();
            return;
        };
        let chained = dot.with_end(parent.end_pos());
        fix.remove(chained);
        fix.insert_after(target, chained.source());
    }
}

fn is_blocked_by_heredoc<'a>(literal: Literal<'a>, cx: &Cx<'a>) -> bool {
    let last = literal.last;
    let ends_on_last_line = last.each_node().any(|node| {
        node.loc(LocKey::HeredocEnd)
            .is_some_and(|end| end.last_line() >= last.last_line())
    });
    let end_line = literal.end.line();
    ends_on_last_line
        || heredocs(literal.node).any(|heredoc| heredoc.first_line() == end_line)
        || (cx.all.cop_enabled("Lint/HeredocMethodCallPosition")
            && last.each_node().filter(|node| node.is_call()).any(|call| {
                call.receiver().is_some_and(|receiver| {
                    receiver.is_any_str()
                        && receiver
                            .loc(LocKey::HeredocEnd)
                            .is_some_and(|end| end.end_pos() < call.end_pos())
                })
            }))
}

pub fn check_brace_layout<'a>(cx: &Cx<'a>, node: Node<'a>, messages: &Messages) {
    let Some(literal) = Literal::new(node) else {
        return;
    };
    if node.is_single_line()
        || (node.is_call() && literal.begin.same_line(literal.end))
        || is_blocked_by_heredoc(literal, cx)
    {
        return;
    }
    let closed_on_last_line = literal.is_closed_on_last_line();
    let opened_on_first_line = literal.begin.line() == literal.first.first_line();
    let message = match (cx.style(), closed_on_last_line) {
        ("symmetrical", false) if opened_on_first_line => messages.same_line,
        ("symmetrical", true) if !opened_on_first_line => messages.new_line,
        ("new_line", true) => messages.always_new_line,
        ("same_line", false) => messages.always_same_line,
        _ => return,
    };
    cx.add(literal.end, message, |fix| literal.correct(cx, fix));
}
