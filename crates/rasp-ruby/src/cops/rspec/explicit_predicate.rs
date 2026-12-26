use crate::ast::Node;
use crate::cop::Cx;
use crate::cops::rspec::call::{arguments_range, block_range, is_chainable, is_own, only_argument};
use crate::cops::rspec::language::RUNNERS;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;

const BUILT_IN: &[&str] = &[
    "be_truthy",
    "be_falsey",
    "be_falsy",
    "have_attributes",
    "have_received",
    "be_between",
    "be_within",
];

fn is_predicate_matcher(cx: &Cx<'_>, node: Node<'_>) -> bool {
    if !node.is(Kind::Send) || node.receiver().is_some() {
        return false;
    }
    let name = node.method_name();
    let is_inflected =
        (name.starts_with("be_") || name.starts_with("have_")) && !name.ends_with('?');
    (is_inflected || matches!(name, "include" | "respond_to"))
        && !BUILT_IN.contains(&name)
        && !cx
            .config
            .strings("AllowedExplicitMatchers")
            .iter()
            .any(|allowed| allowed == name)
}

fn predicate_name(matcher: &str) -> String {
    match matcher {
        "be_a" | "be_an" | "be_a_kind_of" | "be_kind_of" => "is_a?".to_owned(),
        "be_an_instance_of" | "be_instance_of" => "instance_of?".to_owned(),
        _ => match (matcher.strip_prefix("have_"), matcher.strip_prefix("be_")) {
            (Some(rest), _) => format!("has_{rest}?"),
            (None, Some(rest)) => format!("{rest}?"),
            (None, None) => format!("{matcher}?"),
        },
    }
}

fn actual_of(node: Node<'_>) -> Option<Node<'_>> {
    let expect = node
        .receiver()
        .filter(|expect| is_own(*expect, &["expect"]))?;
    only_argument(expect).filter(|_| node.is(Kind::Send) && node.is_method_in(RUNNERS))
}

fn has_misplaced_heredoc(node: Node<'_>, matcher: Node<'_>) -> bool {
    let has_heredoc = matcher
        .arguments()
        .iter()
        .any(|argument| argument.is_any_str() && argument.is_heredoc());
    has_heredoc && node.first_line() != matcher.first_line()
}

fn is_method_name(predicate: &str) -> bool {
    let stem = predicate.trim_end_matches('?');
    !stem.starts_with(|c: char| c.is_ascii_digit())
        && !stem.is_empty()
        && stem.chars().all(|c| c.is_alphanumeric() || c == '_')
}

fn correct<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    call: Node<'a>,
    matcher: Node<'a>,
    block: Option<Range<'a>>,
) -> Option<()> {
    let actual = actual_of(call).filter(|actual| is_chainable(*actual))?;
    let replacement = match (cx.config.truthy("Strict"), call.is_method("to")) {
        (true, true) => "be(true)",
        (true, false) => "be(false)",
        (false, true) => "be_truthy",
        (false, false) => "be_falsey",
    };
    let predicate =
        Some(predicate_name(matcher.method_name())).filter(|name| is_method_name(name))?;
    let arguments = arguments_range(matcher)?.source();
    let block_source = block.map_or("", Range::source);
    fix.replace(matcher, replacement);
    if let Some(block) = block {
        fix.remove(block);
    }
    let source = actual.source();
    fix.replace(
        actual,
        format!("{source}.{predicate}{arguments}{block_source}"),
    );
    fix.replace(call.loc_selector()?, "to");
    Some(())
}

fn message(matcher: Node<'_>) -> String {
    let name = matcher.method_name();
    let predicate = predicate_name(name);
    format!("Prefer using `{predicate}` over `{name}` matcher.")
}

fn check_block<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let call = node.send_node().filter(|call| actual_of(*call).is_some())?;
    let matcher = only_argument(call)
        .filter(|matcher| is_predicate_matcher(cx, *matcher) && !matcher.has_arguments())?;
    cx.add(node, message(matcher), |fix| {
        correct(cx, fix, call, matcher, block_range(call));
    });
    cx.ignore_node(call);
    Some(())
}

fn check_call<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    actual_of(node).filter(|_| !cx.is_part_of_ignored_node(node))?;
    let argument = node.first_argument()?;
    let block = argument.send_node().filter(|_| argument.is(Kind::Block));
    let matcher = Some(block.unwrap_or(argument))
        .filter(|matcher| is_predicate_matcher(cx, *matcher))
        .filter(|matcher| !matcher.is_method("include") || matcher.arguments().len() == 1)?;
    cx.add(node, message(matcher), |fix| {
        if !has_misplaced_heredoc(node, matcher) {
            correct(cx, fix, node, matcher, block_range(matcher));
        }
    });
    Some(())
}

pub fn check_explicit<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    if node.is(Kind::Block) {
        check_block(node, cx)
    } else {
        check_call(node, cx)
    }
}
