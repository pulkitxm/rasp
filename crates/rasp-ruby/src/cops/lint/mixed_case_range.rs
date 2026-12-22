use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::regexp_tree::{Class, Expression, RegexpTree};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Irange, Kind::Erange, Kind::Regexp],
    autocorrect: true,
    make: |_| Box::new(MixedCaseRange),
    ..CopDef::new("Lint/MixedCaseRange")
};

struct MixedCaseRange;

const MSG: &str = "Ranges from upper to lower case ASCII letters may include unintended characters. \
                   Instead of `A-z` (which also includes several symbols) specify each range \
                   individually: `A-Za-z` and individually specify any symbols.";

fn single_char(text: &str) -> Option<char> {
    let mut chars = text.chars();
    chars.next().filter(|_| chars.next().is_none())
}

fn case_range(text: &str) -> Option<(char, char)> {
    match single_char(text)? {
        'a'..='z' => Some(('a', 'z')),
        'A'..='Z' => Some(('A', 'Z')),
        _ => None,
    }
}

fn is_unsafe(first: &str, last: &str) -> bool {
    single_char(first).is_some()
        && single_char(last).is_some()
        && case_range(first) != case_range(last)
}

fn join(first: char, last: char) -> String {
    if first == last {
        first.to_string()
    } else {
        format!("{first}-{last}")
    }
}

fn replacement(source: &str) -> Option<String> {
    let mut parts = source.split('-');
    let (open, close) = (parts.next()?, parts.next()?);
    let (_, last) = case_range(open)?;
    let (first, _) = case_range(close)?;
    Some(join(single_char(open)?, last) + &join(first, single_char(close)?))
}

fn unsafe_pair(set: Expression<'_>) -> Option<(Expression<'_>, Expression<'_>)> {
    let mut bounds = set.children();
    let (first, last) = (bounds.next()?, bounds.next()?);
    (first.class() == Class::Literal
        && last.class() == Class::Literal
        && is_unsafe(first.text(), last.text()))
    .then_some((first, last))
}

fn check_range<'a>(cx: &Cx<'a>, node: Node<'a>) {
    if let (Some(first), Some(last)) = (node.node(0), node.node(1))
        && let (Some(first), Some(last)) = (first.child(0).str(), last.child(0).str())
        && is_unsafe(first, last)
    {
        cx.offense(node, MSG);
    }
}

fn check_regexp<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let (Some(begin), Some(tree)) = (node.loc_begin(), RegexpTree::of(node)) else {
        return;
    };
    let pairs = tree
        .expressions()
        .filter(|set| set.class() == Class::Set)
        .flat_map(Expression::children)
        .filter(|element| element.class().is_set())
        .filter_map(unsafe_pair);
    for (first, last) in pairs {
        let range = first.range(begin.end()).join(last.range(begin.end()));
        if let Some(replacement) = replacement(range.source()) {
            cx.add(range, MSG, |fix| fix.replace(range, replacement));
        }
    }
}

impl<'a> Cop<'a> for MixedCaseRange {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Regexp) {
            check_regexp(cx, node);
        } else {
            check_range(cx, node);
        }
    }
}
