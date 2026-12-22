use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::percent_literal::percent_type;
use crate::kind::Kind;
use crate::parse::parse;
use crate::source::Source;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Str],
    autocorrect: true,
    make: |_| Box::new(PercentQLiterals),
    ..CopDef::new("Style/PercentQLiterals")
};

struct PercentQLiterals;

fn is_equivalent(cx: &Cx<'_>, node: Node<'_>, corrected: &str) -> bool {
    let source = Source::new(cx.path(), corrected.to_owned());
    let parsed = parse(&source, cx.ruby);
    parsed.error.is_none()
        && parsed
            .tree
            .root()
            .is_some_and(|root| root.children().eq(node.children()))
}

impl<'a> Cop<'a> for PercentQLiterals {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (literal_type, prefix, message) = if cx.is_style("lower_case_q") {
            (
                "%Q",
                "%q",
                "Do not use `%Q` unless interpolation is needed. Use `%q`.",
            )
        } else {
            ("%q", "%Q", "Use `%Q` instead of `%q`.")
        };
        if percent_type(node) != Some(literal_type) {
            return;
        }
        let (Some(begin), Some(rest)) = (node.loc_begin(), node.source().get(2..)) else {
            return;
        };
        let corrected = format!("{prefix}{rest}");
        if is_equivalent(cx, node, &corrected) {
            cx.add(begin, message, |fix| fix.replace(node, &corrected));
        }
    }
}
