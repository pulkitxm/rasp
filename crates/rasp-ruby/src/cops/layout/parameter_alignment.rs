use crate::alignment::{Base, check_alignment};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::RubyStr;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    autocorrect: true,
    make: |_| Box::new(ParameterAlignment),
    ..CopDef::new("Layout/ParameterAlignment")
};

struct ParameterAlignment;

impl<'a> Cop<'a> for ParameterAlignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let arguments = node.arguments();
        let (true, Some(keyword)) = (arguments.len() >= 2, node.loc_keyword()) else {
            return;
        };
        let (base, message) = if cx.is_style("with_fixed_indentation") {
            (
                Base::Column(keyword.source_line().indentation() + cx.indentation_width()),
                "Use one level of indentation for parameters following the first line of a \
                 multi-line method definition.",
            )
        } else {
            (
                Base::First,
                "Align the parameters of a method definition if they span more than one line.",
            )
        };
        check_alignment(cx, &arguments, base, message);
    }
}
