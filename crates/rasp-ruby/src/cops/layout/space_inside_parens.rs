use crate::cop::{Cop, CopDef, Cx};
use crate::source::Range;
use crate::tokens::Token;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(SpaceInsideParens),
    ..CopDef::new("Layout/SpaceInsideParens")
};

struct SpaceInsideParens;

fn between<'a>(cx: &Cx<'a>, first: &Token, second: &Token) -> Range<'a> {
    cx.range(first.end as usize, second.begin as usize)
}

fn forbid_space(cx: &Cx<'_>, first: &Token, second: &Token) {
    let space = between(cx, first, second);
    cx.add(space, "Space inside parentheses detected.", |fix| {
        fix.remove(space);
    });
}

fn is_spaced_or_split(cx: &Cx<'_>, first: &Token, second: &Token) -> bool {
    cx.token_line(first) != cx.token_line(second) || cx.has_space_after(first)
}

fn require_space(cx: &Cx<'_>, first: &Token, second: &Token) {
    if is_spaced_or_split(cx, first, second) {
        return;
    }
    let range = if first.is_left_parens() {
        second.range(cx.src).resize(1)
    } else {
        second.range(cx.src)
    };
    cx.add(range, "No space inside parentheses detected.", |fix| {
        fix.insert_before(range, " ");
    });
}

impl<'a> Cop<'a> for SpaceInsideParens {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        for pair in cx.tokens.windows(2) {
            let (first, second) = (&pair[0], &pair[1]);
            let (opens, closes) = (first.is_left_parens(), second.is_right_parens());
            if cx.is_style("no_space") {
                if (opens || closes)
                    && !second.is_comment()
                    && cx.token_line(first) == cx.token_line(second)
                    && cx.has_space_after(first)
                {
                    forbid_space(cx, first, second);
                }
                continue;
            }
            let is_consecutive =
                (opens && second.is_left_parens()) || (first.is_right_parens() && closes);
            if opens && closes {
                if first.end != second.begin {
                    forbid_space(cx, first, second);
                }
            } else if cx.is_style("compact") && is_consecutive {
                if between(cx, first, second).is(" ") {
                    forbid_space(cx, first, second);
                }
            } else if (opens || closes) && !second.is_comment() {
                require_space(cx, first, second);
            }
        }
    }
}
