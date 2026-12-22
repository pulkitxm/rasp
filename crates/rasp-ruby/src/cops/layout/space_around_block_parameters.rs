use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::{Range, RubyStr};
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(SpaceAroundBlockParameters),
    ..CopDef::new("Layout/SpaceAroundBlockParameters")
};

struct SpaceAroundBlockParameters;

fn end_with_comma(args: Range<'_>, last: Range<'_>) -> usize {
    let end = last.end_pos();
    let rest = args.src.slice(end, args.end_pos());
    rest.split_once(',')
        .map_or(end, |(before, _)| end + before.char_len() + 1)
}

fn forbid_space<'a>(cx: &Cx<'a>, begin: usize, end: usize, place: &str) {
    let space = cx.range(begin, end);
    if begin < end && !space.source().contains('\n') {
        cx.add(space, format!("{place} block parameter detected."), |fix| {
            fix.remove(space);
        });
    }
}

fn require_space_after<'a>(cx: &Cx<'a>, at: usize, target: Range<'a>, place: &str) {
    cx.add(target, format!("Space {place} missing."), |fix| {
        fix.insert_after(cx.range(at, at), " ");
    });
}

fn check_inside_pipes<'a>(
    cx: &Cx<'a>,
    args: Range<'a>,
    pipes: [Range<'a>; 2],
    ends: [Node<'a>; 2],
) {
    let first = ends[0].begin_pos();
    let last = end_with_comma(args, ends[1].range());
    let (open, close) = (pipes[0].end_pos(), pipes[1].begin_pos());
    if cx.config.str("EnforcedStyleInsidePipes") == Some("no_space") {
        forbid_space(cx, open, first, "Space before first");
        forbid_space(cx, last, close, "Space after last");
        return;
    }
    if open == first {
        let message = "Space before first block parameter missing.";
        cx.add(ends[0], message, |fix| fix.insert_before(ends[0], " "));
    }
    forbid_space(
        cx,
        open,
        first.saturating_sub(1),
        "Extra space before first",
    );
    if last == close {
        require_space_after(cx, last, ends[1].range(), "after last block parameter");
    }
    forbid_space(cx, last + 1, close, "Extra space after last");
}

fn check_argument<'a>(cx: &Cx<'a>, arg: Node<'a>) {
    if arg.is(Kind::Mlhs) {
        for child in arg.child_nodes() {
            check_argument(cx, child);
        }
    }
    let begin = with_surrounding_space(arg, Space::LEFT).begin_pos();
    let end = arg.begin_pos().saturating_sub(1);
    forbid_space(cx, begin, end, "Extra space before");
}

impl<'a> Cop<'a> for SpaceAroundBlockParameters {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(args) = node.args_node() else {
            return;
        };
        let (Some(open), Some(close)) = (args.loc_begin(), args.loc_end()) else {
            return;
        };
        let children: Vec<_> = args.child_nodes().collect();
        let (Some(&first), Some(&last)) = (children.first(), children.last()) else {
            return;
        };
        if !(open.is("(") && cx.all.cop_enabled("Layout/SpaceInsideParens")) {
            check_inside_pipes(cx, args.range(), [open, close], [first, last]);
        }
        if let Some(body) = node.body()
            && close.end_pos() == body.begin_pos()
        {
            require_space_after(cx, close.end_pos(), close, "after closing `|`");
        }
        for arg in children {
            check_argument(cx, arg);
        }
    }
}
