use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::regexp_captures::regexp_captures;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Regexp],
    make: |_| Box::new(MixedRegexpCaptureTypes),
    ..CopDef::new("Lint/MixedRegexpCaptureTypes")
};

struct MixedRegexpCaptureTypes;

const MSG: &str = "Do not mix named captures and numbered captures in a Regexp literal.";

impl<'a> Cop<'a> for MixedRegexpCaptureTypes {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_interpolation() {
            return;
        }
        let captures = regexp_captures(node);
        if captures.named > 0 && captures.numbered > 0 {
            cx.offense(node, MSG);
        }
    }
}
