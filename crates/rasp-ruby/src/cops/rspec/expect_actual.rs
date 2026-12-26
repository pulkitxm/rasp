use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{has_heredoc, is_own, only_argument};
use crate::cops::rspec::language::RUNNERS;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: RUNNERS,
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(ExpectActual),
    ..CopDef::new("RSpec/ExpectActual")
};

struct ExpectActual;

const SIMPLE: &[Kind] = &[
    Kind::True,
    Kind::False,
    Kind::Nil,
    Kind::Int,
    Kind::Float,
    Kind::Str,
    Kind::Sym,
    Kind::Complex,
    Kind::Rational,
    Kind::Regopt,
];
const COMPLEX: &[Kind] = &[
    Kind::Array,
    Kind::Hash,
    Kind::Pair,
    Kind::Irange,
    Kind::Erange,
    Kind::Regexp,
];

fn is_literal(node: Node<'_>) -> bool {
    node.is_any(SIMPLE) || (node.is_any(COMPLEX) && node.child_nodes().all(is_literal))
}

fn matcher_and_expected(matcher: Node<'_>) -> Option<(&str, Option<Node<'_>>)> {
    if !matcher.is(Kind::Send) {
        return None;
    }
    match matcher.receiver() {
        None => Some((matcher.method_name(), matcher.first_argument())),
        Some(be) if is_own(be, &["be"]) && !be.has_arguments() && matcher.is_method("==") => {
            Some(("be", Some(only_argument(matcher)?)))
        }
        Some(_) => None,
    }
}

fn is_swappable(actual: Node<'_>, expected: Node<'_>) -> bool {
    let has_heredoc = has_heredoc(actual) || has_heredoc(expected);
    !is_literal(expected)
        && !expected.is_any(&[Kind::Splat, Kind::BlockPass])
        && (!has_heredoc || actual.first_line() == expected.first_line())
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let expect = node
        .receiver()
        .filter(|expect| is_own(*expect, &["expect"]))?;
    let actual = only_argument(expect).filter(|actual| is_literal(*actual))?;
    let matcher = only_argument(node)?;
    let (name, expected) = matcher_and_expected(matcher)?;
    if matches!(name, "route_to" | "be_routable") {
        return None;
    }
    let Some(expected) = expected else {
        cx.offense(actual, "Test a non-literal value with `expect(...)`.");
        return None;
    };
    let message = "Provide the actual value you are testing to `expect(...)`.";
    cx.add(actual, message, |fix| {
        if !matches!(name, "eq" | "eql" | "equal" | "be") || !is_swappable(actual, expected) {
            return;
        }
        fix.replace(actual, expected.source());
        if name == "be" {
            fix.replace(expected, actual.source());
        } else {
            fix.replace(matcher, format!("{name}({})", actual.source()));
        }
    });
    Some(())
}

impl<'a> Cop<'a> for ExpectActual {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
