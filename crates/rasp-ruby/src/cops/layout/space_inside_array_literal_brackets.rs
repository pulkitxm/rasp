use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::surrounding_space::{Brackets, correct_space};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::RubyStr;
use crate::tokens::Token;
use crate::util::{Side, side_space_range};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::ArrayPattern, Kind::Array],
    autocorrect: true,
    make: |_| Box::new(SpaceInsideArrayLiteralBrackets),
    ..CopDef::new("Layout/SpaceInsideArrayLiteralBrackets")
};

struct SpaceInsideArrayLiteralBrackets;

struct Array<'c, 'a> {
    cx: &'c Cx<'a>,
    node: Node<'a>,
    tokens: &'a [Token],
    left: usize,
    right: usize,
}

impl<'c, 'a> Array<'c, 'a> {
    fn new(cx: &'c Cx<'a>, node: Node<'a>) -> Option<Self> {
        let tokens = cx.tokens_within(node);
        Some(Self {
            cx,
            node,
            tokens,
            left: tokens.iter().position(Token::is_left_bracket)?,
            right: tokens.iter().rposition(Token::is_right_bracket)?,
        })
    }

    fn brackets(&self) -> (&'a Token, &'a Token) {
        (&self.tokens[self.left], &self.tokens[self.right])
    }

    fn empty_style(&self) -> Option<&'a str> {
        let style = self.cx.config.str("EnforcedStyleForEmptyBrackets");
        (self.left + 1 == self.right).then_some(style.unwrap_or_default())
    }

    fn starts_with_array(&self) -> bool {
        let mut inner = self.tokens[self.left + 1..].iter();
        inner
            .find(|t| !t.is_new_line())
            .is_some_and(Token::is_left_bracket)
    }

    fn ends_with_array(&self) -> bool {
        let mut inner = self.tokens[..self.right].iter().rev();
        inner
            .find(|t| !t.is_new_line())
            .is_some_and(Token::is_right_bracket)
    }

    fn is_closed_on_own_line(&self) -> bool {
        let right = self.tokens[self.right].range(self.cx.src);
        let line = self.cx.line(right.line());
        line.chars()
            .take(right.column())
            .collect::<String>()
            .is_blank()
    }

    fn is_closing_bracket_kept_apart(&self) -> bool {
        let layout = self.cx.all.for_cop("Layout/MultilineArrayBraceLayout");
        let is_new_line_enforced = || {
            self.cx.all.cop_enabled("Layout/MultilineArrayBraceLayout")
                && layout.str("EnforcedStyle") == Some("new_line")
        };
        let left_line = self.cx.token_line(&self.tokens[self.left]);
        self.is_closed_on_own_line()
            && ((self.node.is(Kind::Array) && is_new_line_enforced())
                || (!self.starts_with_array()
                    && self.node.node(0).map(Node::first_line) != Some(left_line)))
    }

    fn correct(&self, fix: &mut Corrector<'a>) {
        let cx = self.cx;
        let (left, right) = self.brackets();
        let empty_style = self.empty_style();
        if empty_style.is_some() || !cx.is_style("compact") {
            correct_space(cx, fix, empty_style, left, right);
            return;
        }
        let (left_range, right_range) = (left.range(cx.src), right.range(cx.src));
        if self.starts_with_array() {
            fix.remove(side_space_range(left_range, Side::Right, true));
        } else if !cx.has_space_after(left) {
            fix.insert_after(left_range, " ");
        }
        if self.is_closing_bracket_kept_apart() {
            return;
        }
        if self.ends_with_array() {
            fix.remove(side_space_range(right_range, Side::Left, true));
        } else if !cx.has_space_before(right) {
            fix.insert_before(right_range, " ");
        }
    }

    fn check(&self) {
        let cx = self.cx;
        let (left, right) = self.brackets();
        let brackets = Brackets {
            cx,
            node: self.node,
            place: "array brackets",
            fix: |fix: &mut Corrector<'a>| self.correct(fix),
        };
        if let Some(style) = self.empty_style() {
            brackets.check_empty(style, left, right);
            return;
        }
        let Some(next) = self.tokens.get(self.left + 1) else {
            return;
        };
        let start_ok = cx.token_line(next) != cx.token_line(left);
        let end_ok = !self.node.is_single_line() && self.is_closed_on_own_line();
        match cx.style() {
            "no_space" => brackets.check_no_space(left, right, next.is_comment(), end_ok),
            "space" => {
                if !start_ok {
                    brackets.require_after(left);
                }
                if !end_ok {
                    brackets.require_before(right);
                }
            }
            _ => {
                if !self.starts_with_array() {
                    if !start_ok {
                        brackets.require_after(left);
                    }
                } else if cx.has_space_after(left) {
                    brackets.forbid_after(left);
                }
                if self.is_closing_bracket_kept_apart() {
                    return;
                }
                if !self.ends_with_array() {
                    if !end_ok {
                        brackets.require_before(right);
                    }
                } else if cx.has_space_before(right) {
                    brackets.forbid_before(right);
                }
            }
        }
    }
}

impl<'a> Cop<'a> for SpaceInsideArrayLiteralBrackets {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Array) && !node.is_square_brackets() {
            return;
        }
        let node = node.ancestor_of(&[Kind::ConstPattern]).unwrap_or(node);
        if let Some(array) = Array::new(cx, node) {
            array.check();
        }
    }
}
