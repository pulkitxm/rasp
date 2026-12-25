use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::If],
    methods: &["min", "max"],
    min_ruby: 24,
    autocorrect: true,
    make: |_| Box::new(ComparableClamp),
    ..CopDef::new("Style/ComparableClamp")
};

struct ComparableClamp;

crate::patterns! {
    IF_ELSIF_ELSE = r"
        {
          (if (send _x :< _min) _min (if (send _max :< _x) _max _x))
          (if (send _min :> _x) _min (if (send _max :< _x) _max _x))
          (if (send _x :< _min) _min (if (send _x :> _max) _max _x))
          (if (send _min :> _x) _min (if (send _x :> _max) _max _x))
          (if (send _max :< _x) _max (if (send _x :< _min) _min _x))
          (if (send _x :> _max) _max (if (send _x :< _min) _min _x))
          (if (send _max :< _x) _max (if (send _min :> _x) _min _x))
          (if (send _x :> _max) _max (if (send _min :> _x) _min _x))
        }";
}

fn is_nested_min_max(node: Node<'_>) -> bool {
    let is_pair_call = |node: Node<'_>, method: &str| {
        node.is(Kind::Send)
            && node.child_count() == 2
            && node.is_method(method)
            && node
                .receiver()
                .is_some_and(|r| r.is(Kind::Array) && r.child_count() == 2)
    };
    let (outer, inner) = if node.is_method("min") {
        ("min", "max")
    } else {
        ("max", "min")
    };
    is_pair_call(node, outer)
        && node
            .receiver()
            .is_some_and(|pair| pair.child_nodes().any(|n| is_pair_call(n, inner)))
}

fn with_parentheses(node: Node<'_>) -> String {
    let needs_parentheses = node.is_any(&[Kind::And, Kind::Or, Kind::If])
        || node.kind().is_range()
        || node.is_assignment()
        || (node.is(Kind::Send) && node.is_operator_method());
    if needs_parentheses {
        format!("({})", node.source())
    } else {
        node.source().to_owned()
    }
}

fn clamp(node: Node<'_>) -> Option<String> {
    let branches = node.branches();
    let [Some(first), Some(second), Some(other)] = branches[..] else {
        return None;
    };
    let condition = node.condition()?;
    let is_other = |side: Option<Node<'_>>| side.is_some_and(|n| n.source() == other.source());
    let is_min = (condition.is_method("<") && is_other(condition.node(0)))
        || (condition.is_method(">") && is_other(condition.node(2)));
    let (min, max) = if is_min {
        (first, second)
    } else {
        (second, first)
    };
    Some(format!(
        "{}.clamp({}, {})",
        with_parentheses(other),
        min.source(),
        max.source()
    ))
}

impl<'a> Cop<'a> for ComparableClamp {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Send) {
            if is_nested_min_max(node) {
                cx.offense(node, "Use `Comparable#clamp` instead.");
            }
            return;
        }
        if !IF_ELSIF_ELSE.matches(node) {
            return;
        }
        let Some(preferred) = clamp(node) else {
            return;
        };
        let message = format!("Use `{preferred}` instead of `if/elsif/else`.");
        cx.add(node, message, |fix| {
            if node.is_elsif() {
                fix.insert_before(node, "else\n");
                fix.replace(node, format!("{}{preferred}", cx.indentation(node)));
            } else {
                fix.replace(node, &preferred);
            }
        });
    }
}
