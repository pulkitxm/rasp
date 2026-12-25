use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::surrounding_space::{Brackets, correct_space};
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Dstr, Kind::Dsym, Kind::Xstr, Kind::Regexp],
    autocorrect: true,
    make: |_| Box::new(SpaceInsideStringInterpolation),
    ..CopDef::new("Layout/SpaceInsideStringInterpolation")
};

struct SpaceInsideStringInterpolation;

impl<'a> Cop<'a> for SpaceInsideStringInterpolation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        for interpolation in node.child_nodes().filter(|child| child.is(Kind::Begin)) {
            let [left, _, .., right] = cx.tokens_within(interpolation) else {
                continue;
            };
            if interpolation.is_multiline() {
                continue;
            }
            let brackets = Brackets {
                cx,
                node: interpolation,
                place: "string interpolation",
                fix: |fix: &mut Corrector<'a>| correct_space(cx, fix, None, left, right),
            };
            brackets.check(left, right);
        }
    }
}
