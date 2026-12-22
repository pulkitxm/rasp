use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::multiline_element::{Element, Opening};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    autocorrect: true,
    make: |_| Box::new(FirstParameterIndentation),
    ..CopDef::new("Layout/FirstParameterIndentation")
};

struct FirstParameterIndentation;

const PARAMETERS: Element = Element {
    align_style: "align_parentheses",
    place: "method args",
    brace: "parenthesis",
    full_brace: "parenthesis",
};

impl<'a> Cop<'a> for FirstParameterIndentation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(first), Some(brace)) = (
            node.first_argument(),
            node.args_node().and_then(Node::loc_begin),
        ) else {
            return;
        };
        let is_incompatible = node.arguments().len() >= 2
            && cx.is_style("align_parentheses")
            && cx.is_fixed_indentation("Layout/ParameterAlignment");
        if is_incompatible || first.range().same_line(brace) {
            return;
        }
        let parenthesis = None;
        PARAMETERS.check_first(cx, first, Opening { brace, parenthesis }, 0, first.into());
    }
}
