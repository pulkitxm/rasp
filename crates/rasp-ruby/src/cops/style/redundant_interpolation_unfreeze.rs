use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Dstr],
    min_ruby: 30,
    autocorrect: true,
    incompatible: &[
        "Layout/MultilineMethodCallBraceLayout",
        "Style/TrailingCommaInArguments",
    ],
    make: |_| Box::new(RedundantInterpolationUnfreeze),
    ..CopDef::new("Style/RedundantInterpolationUnfreeze")
};

struct RedundantInterpolationUnfreeze;

fn is_uninterpolated(node: Node<'_>) -> bool {
    !node
        .descendants()
        .any(|n| n.is_any(&[Kind::Begin, Kind::Ivar, Kind::Cvar, Kind::Gvar]))
        || (node.is_heredoc() && node.child_nodes().all(|child| child.is(Kind::Str)))
}

fn unfreezing_range<'a>(call: Node<'a>) -> Option<Range<'a>> {
    let (receiver, selector) = (call.receiver()?, call.loc_selector()?);
    if !call.is(Kind::Send) {
        return None;
    }
    match call.arguments()[..] {
        [] if receiver.is(Kind::Dstr) && call.is_method_in(&["+@", "dup"]) => Some(selector),
        [argument]
            if argument.is(Kind::Dstr)
                && call.is_method("new")
                && receiver.is_global_const("String") =>
        {
            Some(call.range().begin().join(selector))
        }
        _ => None,
    }
}

impl<'a> Cop<'a> for RedundantInterpolationUnfreeze {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if is_uninterpolated(node) {
            return;
        }
        let Some((call, range)) = node
            .parent()
            .and_then(|call| Some((call.range(), unfreezing_range(call)?)))
        else {
            return;
        };
        let string = node.range();
        if cx
            .comments
            .iter()
            .any(|comment| call.contains(comment.range) && !string.contains(comment.range))
        {
            return;
        }
        let message = "Don't unfreeze interpolated strings as they are already unfrozen.";
        cx.add(range, message, |fix| {
            fix.remove(call.begin().join(string.begin()));
            fix.remove(string.end().join(call.end()));
        });
    }
}
