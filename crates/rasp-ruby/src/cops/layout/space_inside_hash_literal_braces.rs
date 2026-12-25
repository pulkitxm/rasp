use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::{RubyStr, is_space};
use crate::tokens::Token;
use crate::util::{Side, side_space_range};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::HashPattern, Kind::Hash],
    autocorrect: true,
    make: |_| Box::new(SpaceInsideHashLiteralBraces),
    ..CopDef::new("Layout/SpaceInsideHashLiteralBraces")
};

struct SpaceInsideHashLiteralBraces;

fn is_empty_tight(cx: &Cx<'_>) -> bool {
    cx.config.str("EnforcedStyleForEmptyBraces") == Some("no_space")
}

fn check<'a>(cx: &Cx<'a>, first: &Token, second: &Token) {
    if cx.token_line(first) < cx.token_line(second) || second.is_comment() {
        return;
    }
    let is_empty = first.is_left_brace() && second.is_right_curly_brace();
    let expects_space = if first.kind == second.kind && cx.is_style("compact") {
        false
    } else if is_empty {
        !is_empty_tight(cx)
    } else {
        !cx.is_style("no_space")
    };
    if cx.has_space_after(first) == expects_space {
        return;
    }
    let (token, side) = if first.is_left_brace() {
        (first, Side::Right)
    } else {
        (second, Side::Left)
    };
    let brace = token.range(cx.src);
    let place = if is_empty {
        "empty hash literal braces"
    } else {
        brace.source()
    };
    if expects_space {
        cx.add(brace, format!("Space inside {place} missing."), |fix| {
            if brace.is("{") {
                fix.insert_after(brace, " ");
            } else {
                fix.insert_before(brace, " ");
            }
        });
        return;
    }
    let space = side_space_range(brace, side, false);
    cx.add(space, format!("Space inside {place} detected."), |fix| {
        if space.source().contains(is_space) {
            fix.remove(space);
        } else {
            fix.insert_before(space, " ");
        }
    });
}

impl<'a> Cop<'a> for SpaceInsideHashLiteralBraces {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let tokens = cx.tokens_within(node);
        let ([first, second, ..], [.., before_last, last]) = (tokens, tokens) else {
            return;
        };
        if !first.is_left_brace() || !last.is_right_curly_brace() {
            return;
        }
        check(cx, first, second);
        if tokens.len() > 2 {
            check(cx, before_last, last);
        }
        if !is_empty_tight(cx) {
            return;
        }
        let inside = match (node.loc_begin(), node.loc_end()) {
            (Some(begin), Some(end)) => cx.range(begin.end_pos(), end.begin_pos()),
            _ => node.range(),
        };
        if !inside.is_empty() && inside.source().is_blank() {
            let message = "Space inside empty hash literal braces detected.";
            cx.add(inside, message, |fix| fix.remove(inside));
        }
    }
}
