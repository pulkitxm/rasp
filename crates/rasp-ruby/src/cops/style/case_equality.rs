use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["==="],
    autocorrect: true,
    make: |_| Box::new(CaseEquality),
    ..CopDef::new("Style/CaseEquality")
};

struct CaseEquality;

fn is_self_class(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.child_count() == 2
        && node.is_method("class")
        && node.is_self_receiver()
}

fn requires_parentheses(node: Node<'_>) -> bool {
    node.is_any(&[Kind::And, Kind::Or, Kind::If, Kind::Irange, Kind::Erange])
        || node.is_assignment()
        || (node.is(Kind::Send) && node.is_operator_method())
}

fn is_a(lhs: Node<'_>, rhs: Node<'_>) -> String {
    if requires_parentheses(rhs) {
        format!("({}).is_a?({})", rhs.source(), lhs.source())
    } else {
        format!("{}.is_a?({})", rhs.source(), lhs.source())
    }
}

fn replacement(cx: &Cx<'_>, lhs: Node<'_>, rhs: Node<'_>) -> Option<String> {
    match lhs.kind() {
        Kind::Begin => {
            let range = lhs.node(0).filter(|n| n.kind().is_range())?;
            let is_cover = cx.ruby >= 27 && !range.child_nodes().all(|n| n.kind().is_numeric());
            let method = if is_cover { "cover?" } else { "include?" };
            Some(format!("{}.{method}({})", lhs.source(), rhs.source()))
        }
        Kind::Const => Some(is_a(lhs, rhs)),
        _ => is_self_class(lhs).then(|| is_a(lhs, rhs)),
    }
}

impl<'a> Cop<'a> for CaseEquality {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(lhs), &[rhs], Some(selector)) = (
            node.receiver(),
            node.arguments().as_slice(),
            node.loc_selector(),
        ) else {
            return;
        };
        let is_module_name = || lhs.short_name().chars().any(char::is_lowercase);
        if (lhs.is(Kind::Const) && (cx.config.truthy("AllowOnConstant") || !is_module_name()))
            || (is_self_class(lhs) && cx.config.truthy("AllowOnSelfClass"))
            || lhs.is(Kind::Regexp)
        {
            return;
        }
        let message = "Avoid the use of the case equality operator `===`.";
        cx.add(selector, message, |fix| {
            if let Some(replacement) = replacement(cx, lhs, rhs) {
                fix.replace(node, replacement);
            }
        });
    }
}
