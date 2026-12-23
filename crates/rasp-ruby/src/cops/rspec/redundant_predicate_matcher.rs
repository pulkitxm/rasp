use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &[
        "be_all",
        "be_cover",
        "be_end_with",
        "be_eql",
        "be_equal",
        "be_exist",
        "be_exists",
        "be_include",
        "be_match",
        "be_respond_to",
        "be_start_with",
    ],
    autocorrect: true,
    make: |_| Box::new(RedundantPredicateMatcher),
    ..CopDef::new("RSpec/RedundantPredicateMatcher")
};

struct RedundantPredicateMatcher;

fn is_equivalent(matcher: &str, node: Node<'_>) -> bool {
    let arguments = node.arguments();
    let [argument] = arguments[..] else {
        return false;
    };
    match matcher {
        "start_with" | "end_with" => argument.is(Kind::Str),
        "include" => argument.is_basic_literal(),
        "match" => false,
        _ => !argument.is_any(&[Kind::Splat, Kind::BlockPass]),
    }
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let argument = node.first_argument()?;
    if node.parent().is_some_and(|parent| parent.is(Kind::Block)) {
        return None;
    }
    let current = node.method_name();
    if current == "be_all" && !argument.is(Kind::Send) {
        return None;
    }
    let preferred = match current.strip_prefix("be_")? {
        "exists" => "exist",
        other => other,
    };
    let selector = node.loc_selector()?;
    cx.add(
        node,
        format!("Use `{preferred}` instead of `{current}`."),
        |fix| {
            if current != "be_all" && (is_equivalent(preferred, node) || !cx.keeps_code()) {
                fix.replace(selector, preferred);
            }
        },
    );
    Some(())
}

impl<'a> Cop<'a> for RedundantPredicateMatcher {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
