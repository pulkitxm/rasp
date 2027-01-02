use rustc_hash::FxHashSet;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::reparse::is_correction;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["*", "+", "&", "|", "^"],
    autocorrect: true,
    make: |cx| {
        Box::new(YodaExpression {
            operators: cx.config.strings("SupportedOperators"),
            offended: FxHashSet::default(),
        })
    },
    ..CopDef::new("Style/YodaExpression")
};

struct YodaExpression {
    operators: Vec<String>,
    offended: FxHashSet<u32>,
}

fn is_constant(node: Node<'_>) -> bool {
    node.kind().is_numeric() || node.is(Kind::Const)
}

fn is_operand(node: Node<'_>) -> bool {
    (!node.is(Kind::Hash) || node.is_braces())
        && !node.is_any(&[
            Kind::Splat,
            Kind::BlockPass,
            Kind::ForwardedArgs,
            Kind::ForwardedRestarg,
            Kind::ForwardedKwrestarg,
        ])
}

fn is_swap_safe<'a>(cx: &Cx<'a>, node: Node<'a>, lhs: Node<'a>, rhs: Node<'a>) -> bool {
    if rhs.source().starts_with('{') {
        return is_correction(
            cx,
            |fix| fix.swap(lhs, rhs),
            |corrected, _, moved| {
                let begin = moved(node.begin_pos());
                corrected
                    .each_node()
                    .any(|found| found.begin_pos() == begin && found.is(Kind::Hash))
            },
        );
    }
    let is_loose = (rhs.is_operator_method() && rhs.loc_dot().is_none())
        || rhs.kind().is_operator_keyword()
        || rhs.kind().is_range()
        || rhs.is_any(&[Kind::If, Kind::Defined]);
    !rhs.is_assignment() && (node.loc_dot().is_none() || !is_loose)
}

impl<'a> Cop<'a> for YodaExpression {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(lhs), Some(rhs)) = (node.receiver(), node.first_argument()) else {
            return;
        };
        let is_supported = self.operators.iter().any(|name| node.is_method(name));
        if !is_supported || !is_constant(lhs) || is_constant(rhs) || !is_operand(rhs) {
            return;
        }
        let is_offended = |ancestor: Node<'a>| self.offended.contains(&ancestor.id());
        if node.ancestors().any(is_offended) {
            return;
        }
        let message = format!("Non-literal operand (`{}`) should be first.", rhs.source());
        cx.add(node, message, |fix| {
            if is_swap_safe(cx, node, lhs, rhs) {
                fix.swap(lhs, rhs);
            }
        });
        self.offended.insert(node.id());
    }
}
