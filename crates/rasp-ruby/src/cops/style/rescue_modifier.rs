use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::parentheses_corrector::correct_parentheses;
use crate::cops::shared::rescue_node::is_rescue_modifier;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Resbody],
    autocorrect: true,
    make: |_| Box::new(RescueModifier),
    ..CopDef::new("Style/RescueModifier")
};

struct RescueModifier;

fn last_heredoc_end(node: Node<'_>) -> Option<Range<'_>> {
    node.each_node()
        .filter_map(|child| child.loc(LocKey::HeredocEnd))
        .max_by_key(|end| end.end_pos())
}

fn is_inside_corrected_rescue<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    node.ancestors()
        .filter(|ancestor| ancestor.is(Kind::Resbody))
        .filter_map(Node::parent)
        .any(|rescue| cx.is_ignored_node(rescue))
}

fn correct_rescue<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    is_parenthesized: bool,
) {
    let handler = node.resbody_branches().first().and_then(|b| b.body());
    let (Some(operation), Some(handler)) = (node.body(), handler) else {
        cx.abort();
        return;
    };
    let column = node.column().saturating_sub(usize::from(is_parenthesized));
    let offset = spaces(column);
    let indentation = spaces(column + cx.indentation_width());
    if operation.is(Kind::Array) && !operation.is_bracketed() {
        fix.wrap(operation, "[", "]");
    }
    fix.remove(node.range().with_begin(operation.end_pos()));
    fix.insert_before(operation, format!("begin\n{indentation}"));
    fix.insert_after(
        last_heredoc_end(operation).unwrap_or_else(|| operation.range()),
        format!(
            "\n{offset}rescue\n{indentation}{}\n{offset}end",
            handler.source()
        ),
    );
}

impl<'a> Cop<'a> for RescueModifier {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(rescue) = node.parent().filter(|_| is_rescue_modifier(cx, node)) else {
            return;
        };
        cx.add(
            rescue,
            "Avoid using `rescue` in its modifier form.",
            |fix| {
                if last_heredoc_end(node).is_some() || is_inside_corrected_rescue(cx, rescue) {
                    return;
                }
                let parentheses = rescue.parent().filter(|parent| parent.is_parenthesized());
                correct_rescue(cx, fix, rescue, parentheses.is_some());
                if let Some(parentheses) = parentheses {
                    correct_parentheses(cx, fix, parentheses);
                }
                cx.ignore_node(rescue);
            },
        );
    }
}
