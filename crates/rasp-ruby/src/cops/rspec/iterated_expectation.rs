use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{has_heredoc, is_own, only_argument};
use crate::cops::rspec::language::Language;
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block, Kind::Numblock, Kind::Itblock],
    autocorrect: true,
    make: |_| Box::new(IteratedExpectation),
    ..CopDef::new("RSpec/IteratedExpectation")
};

struct IteratedExpectation;

const MATCHERS: &[&str] = &[
    "be",
    "contain_exactly",
    "cover",
    "end_with",
    "eq",
    "eql",
    "equal",
    "exist",
    "have_attributes",
    "have_key",
    "include",
    "match",
    "match_array",
    "respond_to",
    "start_with",
];

fn is_expectation(node: Node<'_>, name: &str) -> bool {
    node.is(Kind::Send)
        && node.is_method("to")
        && node.receiver().is_some_and(|expect| {
            is_own(expect, &["expect"])
                && only_argument(expect)
                    .is_some_and(|actual| actual.is(Kind::Lvar) && actual.sym(0) == Some(name))
        })
}

fn parameter_name(block: Node<'_>) -> Option<&str> {
    match block.kind() {
        Kind::Numblock => Some("_1"),
        Kind::Itblock => Some("it"),
        _ => match block.arguments()[..] {
            [argument] if argument.is(Kind::Arg) => argument.sym(0),
            _ => None,
        },
    }
}

fn is_fixed(value: Node<'_>) -> bool {
    match value.kind() {
        Kind::Const | Kind::Lvar | Kind::Ivar | Kind::Str => true,
        Kind::Array | Kind::Hash | Kind::Pair | Kind::Begin => value.child_nodes().all(is_fixed),
        kind => kind.is_basic_literal() || is_fixed_matcher(value),
    }
}

fn is_fixed_matcher(matcher: Node<'_>) -> bool {
    let is_comparison = matcher.is_operator_method()
        && matcher
            .receiver()
            .is_some_and(|be| is_own(be, &["be"]) && !be.has_arguments());
    let is_known = matcher.is(Kind::Send)
        && matcher.receiver().is_none()
        && (matcher.is_method_in(MATCHERS) || matcher.method_name().starts_with("be_"));
    (is_comparison || is_known) && matcher.arguments().into_iter().all(is_fixed)
}

fn is_ignored(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return true;
    };
    let is_last = parent
        .last_child()
        .node()
        .is_some_and(|last| last.same(node));
    match parent.kind() {
        Kind::Begin => !is_last || is_ignored(cx, parent),
        Kind::Block => {
            let language = Language::of(cx);
            language.is_example(parent) || language.is_hook(parent)
        }
        _ => false,
    }
}

fn correct<'a>(fix: &mut Corrector<'a>, block: Node<'a>, body: Node<'a>, name: &str) -> Option<()> {
    let matcher = only_argument(body)?;
    let uses_parameter = matcher
        .descendants()
        .any(|inner| inner.is(Kind::Lvar) && inner.sym(0) == Some(name));
    let collection = block.receiver()?;
    if !uses_parameter && !has_heredoc(block) {
        let (collection, matcher) = (collection.source(), matcher.source());
        fix.replace(block, format!("expect({collection}).to all({matcher})"));
    }
    Some(())
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let call = node
        .send_node()
        .filter(|call| call.is(Kind::Send) && call.is_method("each") && !call.has_arguments())?;
    let (name, body) = (parameter_name(node)?, node.body()?);
    let message = "Prefer using the `all` matcher instead of iterating over an array.";
    if is_expectation(body, name) {
        cx.add(call, message, |fix| {
            let keeps_result =
                is_ignored(cx, node) && only_argument(body).is_some_and(is_fixed_matcher);
            if keeps_result || !cx.keeps_code() {
                correct(fix, node, body, name);
            }
        });
    } else if body.child_nodes().next().is_some()
        && body.child_nodes().all(|child| is_expectation(child, name))
    {
        cx.offense(call, message);
    }
    Some(())
}

impl<'a> Cop<'a> for IteratedExpectation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
