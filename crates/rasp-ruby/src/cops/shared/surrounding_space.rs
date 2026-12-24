use crate::ast::Node;
use crate::cop::Cx;
use crate::rewriter::Corrector;
use crate::tokens::Token;
use crate::util::{
    Side, add_space_between, empty_corrections, is_blank, is_offending_empty_no_space,
    is_offending_empty_space, remove_space_between, side_space_range,
};

const NO_SPACE: &str = "Do not use";
const SPACE: &str = "Use";

pub struct Brackets<'c, 'a, F> {
    pub cx: &'c Cx<'a>,
    pub node: Node<'a>,
    pub place: &'static str,
    pub fix: F,
}

impl<'a, F: Fn(&mut Corrector<'a>)> Brackets<'_, 'a, F> {
    fn has_blank_after(&self, token: &Token) -> bool {
        self.cx.src.char(token.end as usize).is_some_and(is_blank)
    }

    fn has_blank_before(&self, token: &Token) -> bool {
        let before = (token.begin as usize).saturating_sub(1);
        self.cx.src.char(before).is_some_and(is_blank)
    }

    fn offense(&self, token: &Token, side: Side, command: &str) {
        let Self {
            cx,
            node,
            place,
            fix: correct,
        } = self;
        let range = side_space_range(token.range(cx.src), side, false);
        cx.add(range, format!("{command} space inside {place}."), |fix| {
            if !cx.is_ignored_node(*node) {
                correct(fix);
            }
            cx.ignore_node(*node);
        });
    }

    pub fn forbid_after(&self, left: &Token) {
        self.offense(left, Side::Right, NO_SPACE);
    }

    pub fn forbid_before(&self, right: &Token) {
        self.offense(right, Side::Left, NO_SPACE);
    }

    pub fn check_no_space(&self, left: &Token, right: &Token, start_ok: bool, end_ok: bool) {
        if self.has_blank_after(left) && !start_ok {
            self.forbid_after(left);
        }
        if self.has_blank_before(right) && !end_ok {
            self.forbid_before(right);
        }
    }

    pub fn require_after(&self, left: &Token) {
        if !self.has_blank_after(left) {
            self.offense(left, Side::Both, SPACE);
        }
    }

    pub fn require_before(&self, right: &Token) {
        if !self.has_blank_before(right) {
            self.offense(right, Side::Both, SPACE);
        }
    }

    pub fn check(&self, left: &Token, right: &Token) {
        if self.cx.is_style("no_space") {
            self.check_no_space(left, right, false, false);
        } else {
            self.require_after(left);
            self.require_before(right);
        }
    }

    pub fn check_empty(&self, style: &str, left: &Token, right: &Token) {
        let command = if is_offending_empty_space(self.cx, style, left, right) {
            "Use one"
        } else if is_offending_empty_no_space(style, left, right) {
            NO_SPACE
        } else {
            return;
        };
        let range = self.cx.range(left.begin as usize, right.end as usize);
        let message = format!("{command} space inside empty {}.", self.place);
        self.cx.add(range, message, &self.fix);
    }
}

pub fn correct_space<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    empty_style: Option<&str>,
    left: &Token,
    right: &Token,
) {
    if let Some(style) = empty_style {
        empty_corrections(cx, fix, style, left, right);
    } else if cx.is_style("no_space") {
        remove_space_between(cx, fix, left, right);
    } else {
        add_space_between(cx, fix, left, right);
    }
}
