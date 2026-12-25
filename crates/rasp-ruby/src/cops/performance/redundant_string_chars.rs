use super::sources;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &[
        "[]", "slice", "first", "last", "take", "length", "size", "empty?",
    ],
    autocorrect: true,
    make: |_| Box::new(RedundantStringChars),
    ..CopDef::new("Performance/RedundantStringChars")
};

crate::patterns! {
    CHARS = r"(send $(send !nil? :chars) ...)";
}

struct RedundantStringChars;

fn is_same_part(method: &str, argument: Option<Node<'_>>) -> bool {
    argument.is_none_or(|argument| match argument.kind() {
        Kind::Int => method != "slice",
        Kind::Irange | Kind::Erange => argument
            .node(0)
            .is_some_and(|begin| begin.child(0).int() == Some(0)),
        kind => {
            matches!(method, "first" | "take")
                && matches!(
                    kind,
                    Kind::Lvar | Kind::Ivar | Kind::Cvar | Kind::Gvar | Kind::Const
                )
        }
    })
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let chars = CHARS.captures(node)?[0].node()?;
    let (method, arguments) = (node.method_name(), node.arguments());
    if (method == "last" && !arguments.is_empty()) || arguments.len() == 2 {
        return None;
    }
    let first = arguments.first();
    let list = sources(&arguments);
    let better = match (method, first) {
        ("slice", _) => format!("[{list}].chars"),
        ("[]" | "first", Some(first)) if first.kind().is_range() => format!("[{list}].chars"),
        ("first" | "take", Some(first)) => format!("[0...{}].chars", first.source()),
        ("[]", Some(first)) => format!("[{}]", first.source()),
        ("[]" | "first", None) => "[0]".to_owned(),
        ("last", _) => "[-1]".to_owned(),
        ("take", None) => return None,
        _ => format!(".{method}"),
    };
    let current = match (method, first) {
        ("[]", _) => format!("chars[{list}]"),
        (_, Some(_)) => format!("chars.{method}({list})"),
        _ => format!("chars.{method}"),
    };
    let dot = chars.loc_dot()?;
    cx.add(
        chars.loc_selector()?.with_end(node.end_pos()),
        format!("Use `{better}` instead of `{current}`."),
        |fix| {
            if !cx.keeps_code() || is_same_part(method, first.copied()) {
                fix.replace(dot.with_end(node.end_pos()), &better);
            }
        },
    );
    Some(())
}

impl<'a> Cop<'a> for RedundantStringChars {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
