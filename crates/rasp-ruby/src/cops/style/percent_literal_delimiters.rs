use crate::ast::Child;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::percent_literal::percent_type;
use crate::cops::shared::preferred_delimiters::preferred_delimiters;
use crate::kind::Kind;
use crate::util::contents_range;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Str,
        Kind::Sym,
        Kind::Dstr,
        Kind::Xstr,
        Kind::Regexp,
        Kind::Array,
    ],
    autocorrect: true,
    make: |_| Box::new(PercentLiteralDelimiters),
    ..CopDef::new("Style/PercentLiteralDelimiters")
};

struct PercentLiteralDelimiters;

fn percent_types(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Array => &["%w", "%W", "%i", "%I"],
        Kind::Regexp => &["%r"],
        Kind::Sym => &["%s"],
        Kind::Xstr => &["%x"],
        _ => &["%", "%Q", "%q"],
    }
}

fn is_containing(node: Node<'_>, delimiters: (char, char)) -> bool {
    let contains = |text: &str| text.contains([delimiters.0, delimiters.1]);
    node.children().any(|child| match child {
        Child::Str(bytes) => contains(&String::from_utf8_lossy(bytes)),
        Child::Sym(name) => contains(name),
        Child::Node(node) => node.is_any(&[Kind::Str, Kind::Sym]) && contains(node.source()),
        _ => false,
    })
}

fn is_escaping(node: Node<'_>, delimiters: (char, char)) -> bool {
    let mut chars = contents_range(node)
        .map_or("", |range| range.source())
        .chars();
    while let Some(c) = chars.next() {
        if c == '\\'
            && chars
                .next()
                .is_some_and(|c| c == delimiters.0 || c == delimiters.1)
        {
            return true;
        }
    }
    false
}

const fn matching_pair(open: char) -> (char, char) {
    match open {
        '(' => ('(', ')'),
        '[' => ('[', ']'),
        '{' => ('{', '}'),
        '<' => ('<', '>'),
        _ => (open, open),
    }
}

impl<'a> Cop<'a> for PercentLiteralDelimiters {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(literal_type) = percent_type(node)
            .filter(|literal_type| percent_types(node.kind()).contains(literal_type))
        else {
            return;
        };
        let Some((begin, end)) = node.loc_begin().zip(node.loc_end()) else {
            return;
        };
        let Some((open, close)) = preferred_delimiters(cx, literal_type) else {
            cx.abort();
            return;
        };
        let used = begin.source().chars().next_back().unwrap_or(open);
        let is_conflicting = match literal_type {
            "%w" | "%i" => is_containing(node, matching_pair(used)),
            "%q" | "%s" | "%r" => is_escaping(node, matching_pair(used)),
            _ => false,
        };
        if used == open || is_containing(node, (open, close)) || is_conflicting {
            return;
        }
        let message =
            format!("`{literal_type}`-literals should be delimited by `{open}` and `{close}`.");
        cx.add(node, message, |fix| {
            fix.replace(begin, format!("{literal_type}{open}"));
            fix.replace(end, close.to_string());
        });
    }
}
