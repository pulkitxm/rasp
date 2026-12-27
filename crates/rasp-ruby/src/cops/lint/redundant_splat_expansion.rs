use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Splat],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(RedundantSplatExpansion),
    ..CopDef::new("Lint/RedundantSplatExpansion")
};

struct RedundantSplatExpansion;

const MSG: &str = "Replace splat expansion with comma separated values.";
const ARRAY_PARAM_MSG: &str = "Pass array contents as separate arguments.";

fn is_array_new(node: Node<'_>) -> bool {
    let send = if node.is(Kind::Block) {
        node.send_node()
    } else {
        Some(node)
    };
    send.is_some_and(|send| {
        send.is(Kind::Send)
            && send.is_method("new")
            && send
                .receiver()
                .is_some_and(|receiver| receiver.is_global_const("Array"))
    })
}

fn is_redundant(splat: Node<'_>, parent: Node<'_>, value: Node<'_>) -> bool {
    if value.is_any(&[Kind::Str, Kind::Dstr, Kind::Int, Kind::Float]) {
        return true;
    }
    if value.is(Kind::Array) {
        return value.child_count() > 0;
    }
    is_array_new(value)
        && parent.is(Kind::Array)
        && (value.is(Kind::Block) || parent.child_count() == 1)
        && splat.parent().and_then(Node::parent).is_none_or(|outer| {
            outer.is_any(&[
                Kind::Lvasgn,
                Kind::Ivasgn,
                Kind::Cvasgn,
                Kind::Gvasgn,
                Kind::Casgn,
            ])
        })
}

fn is_part_of_array(parent: Node<'_>) -> bool {
    parent.is(Kind::Array) && parent.loc_begin().is_some() && parent.loc_end().is_some()
}

fn elements(array: Node<'_>) -> String {
    let sources: Vec<_> = array.child_nodes().map(Node::source).collect();
    let (opening, separator, closing) = if array.is_percent_literal_of("w") {
        ("'", "', '", "'")
    } else if array.is_percent_literal_of("W") {
        ("\"", "\", \"", "\"")
    } else if array.is_percent_literal_of("i") {
        (":", ", :", "")
    } else if array.is_percent_literal_of("I") {
        (":\"", "\", :\"", "\"")
    } else {
        ("", ", ", "")
    };
    format!("{opening}{}{closing}", sources.join(separator))
}

fn replacement<'a>(
    splat: Node<'a>,
    parent: Node<'a>,
    value: Node<'a>,
) -> Option<(Range<'a>, String)> {
    let source = value.source();
    if is_array_new(value) {
        let whole = if parent.is(Kind::Array) {
            parent
        } else {
            splat
        };
        return Some((whole.range(), source.to_owned()));
    }
    if !value.is(Kind::Array) {
        let text = if parent.is(Kind::Array) && !parent.is_bracketed() {
            format!("[{source}]")
        } else {
            source.to_owned()
        };
        return Some((splat.range(), text));
    }
    let drops_brackets = parent.is(Kind::When)
        || parent.is_call()
        || is_part_of_array(parent)
        || parent.parent().is_some_and(|outer| outer.is(Kind::Resbody));
    if drops_brackets {
        Some((splat.range(), elements(value)))
    } else {
        Some((splat.loc_operator()?, String::new()))
    }
}

impl<'a> Cop<'a> for RedundantSplatExpansion {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(parent), Some(value)) = (node.parent(), node.node(0)) else {
            return;
        };
        if !is_redundant(node, parent, value) {
            return;
        }
        let is_separate = value.is(Kind::Array) && (parent.is_call() || is_part_of_array(parent));
        let is_allowed = cx.config.bool("AllowPercentLiteralArrayArgument") != Some(false)
            && parent.is_call()
            && value.is_percent_literal_of("wWiI");
        if is_separate && is_allowed {
            return;
        }
        let message = if is_separate { ARRAY_PARAM_MSG } else { MSG };
        cx.add(node, message, |fix| {
            if let Some((range, text)) = replacement(node, parent, value) {
                fix.replace(range, text);
            }
        });
    }
}
