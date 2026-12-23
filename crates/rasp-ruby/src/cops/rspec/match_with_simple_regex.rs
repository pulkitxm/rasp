use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::{is_own, only_argument};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::literal::single_quoted;
use crate::cops::rspec::scope::is_inside_example;
use crate::cops::shared::regexp_tree::{Class, Expression, RegexpTree};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["match"],
    autocorrect: true,
    make: |_| Box::new(MatchWithSimpleRegex),
    ..CopDef::new("RSpec/MatchWithSimpleRegex")
};

struct MatchWithSimpleRegex;

const SPECIAL_ESCAPES: &str = "aefnrtvuxcCM01234567";

fn literal_character(expression: Expression<'_>) -> Option<String> {
    if expression.quantifier().is_some() {
        return None;
    }
    match expression.class() {
        Class::Literal => Some(expression.text().to_owned()),
        Class::Escape => {
            let escaped = expression.text().chars().nth(1)?;
            (!SPECIAL_ESCAPES.contains(escaped)).then(|| escaped.to_string())
        }
        _ => None,
    }
}

fn plain_text(regexp: Node<'_>) -> Option<String> {
    let has_options = regexp.last_child().node()?.child_count() > 0;
    if regexp.is_interpolation() || has_options {
        return None;
    }
    let tree = RegexpTree::of(regexp)?;
    let root = tree.expressions().next()?;
    root.children().map(literal_character).collect()
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let regexp = only_argument(node).filter(|argument| argument.is(Kind::Regexp))?;
    let is_included = node
        .parent()
        .is_some_and(|parent| is_own(parent, &["include"]));
    if node.receiver().is_some() || is_included || !is_inside_example(Language::of(cx), node) {
        return None;
    }
    let text = single_quoted(&plain_text(regexp)?);
    let message =
        format!("Prefer using `include({text})` when the regex is a simple string literal.");
    cx.add(node, message, |fix| {
        fix.replace(node, format!("include({text})"))
    });
    Some(())
}

impl<'a> Cop<'a> for MatchWithSimpleRegex {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
