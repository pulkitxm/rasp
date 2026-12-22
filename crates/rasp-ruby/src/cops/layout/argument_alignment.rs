use crate::alignment::{Base, check_alignment};
use crate::ast::Node;
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    autocorrect: true,
    make: |_| Box::new(ArgumentAlignment),
    ..CopDef::new("Layout/ArgumentAlignment")
};

struct ArgumentAlignment;

fn is_separator_enforced(cx: &Cx<'_>) -> bool {
    let config = cx.all.for_enabled_cop("Layout/HashAlignment");
    ["EnforcedColonStyle", "EnforcedHashRocketStyle"]
        .iter()
        .filter_map(|key| config.get(key))
        .flat_map(Value::strings)
        .any(|style| style == "separator")
}

fn is_braceless_hash(node: Node<'_>) -> bool {
    node.is(Kind::Hash) && !node.is_braces()
}

impl<'a> Cop<'a> for ArgumentAlignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let arguments = node.arguments();
        let (Some(&first), Some(&last)) = (arguments.first(), arguments.last()) else {
            return;
        };
        let is_operator =
            node.is_binary_operation() && !node.is_method("[]") && node.loc_dot().is_none();
        let fixed = cx.is_style("with_fixed_indentation");
        if (arguments.len() < 2 && !(first.is(Kind::Hash) && first.pairs().len() >= 2))
            || node.is_method("[]=")
            || is_operator
            || (cx.is_style("with_first_argument") && is_separator_enforced(cx))
        {
            return;
        }
        let items = if fixed {
            let mut items = arguments[..arguments.len() - 1].to_vec();
            if !is_braceless_hash(last) {
                items.push(last);
            } else if !is_separator_enforced(cx) {
                items.extend(last.pairs());
            }
            items
        } else if is_braceless_hash(first) {
            first.pairs()
        } else {
            arguments
        };
        if fixed || items.is_empty() {
            let line = node.selector().or(node.loc_begin()).map_or(1, |l| l.line());
            check_alignment(
                cx,
                &items,
                Base::Column(cx.line_indentation(line) + cx.indentation_width()),
                "Use one level of indentation for arguments following the first line of a \
                 multi-line method call.",
            );
        } else {
            check_alignment(
                cx,
                &items,
                Base::First,
                "Align the arguments of a method call if they span more than one line.",
            );
        }
    }
}
