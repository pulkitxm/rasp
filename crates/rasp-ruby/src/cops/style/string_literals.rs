use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::string_literals_help::{
    correct_quotes, is_inside_interpolation, is_wrong_quotes,
};
use crate::kind::Kind;
use crate::source::Range;
use crate::util::is_double_quotes_required;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Dstr, Kind::Str, Kind::Regexp],
    autocorrect: true,
    make: |_| Box::new(StringLiterals),
    ..CopDef::new("Style/StringLiterals")
};

struct StringLiterals;

fn message(cx: &Cx<'_>) -> &'static str {
    if cx.is_style("single_quotes") {
        "Prefer single-quoted strings when you don't need string interpolation or special symbols."
    } else {
        "Prefer double-quoted strings unless you need single quotes to avoid extra backslashes for \
         escaping."
    }
}

fn quote_styles<'a>(node: Node<'a>, children: &[Node<'a>]) -> Option<Vec<&'a str>> {
    let begins: Vec<_> = children.iter().map(|child| child.loc_begin()).collect();
    if begins.iter().all(Option::is_none) {
        return Some(vec![node.loc_begin()?.source()]);
    }
    let mut styles: Vec<_> = begins
        .into_iter()
        .map(|begin| begin.map(Range::source))
        .collect::<Option<_>>()?;
    styles.dedup();
    Some(styles)
}

fn is_multiline_offense(cx: &Cx<'_>, children: &[Node<'_>], quote: &str) -> bool {
    match (cx.style(), quote) {
        ("double_quotes", "'") => children
            .iter()
            .all(|child| is_wrong_quotes(cx, child.source())),
        ("single_quotes", "\"") => !children
            .iter()
            .any(|child| child.is(Kind::Dstr) || is_double_quotes_required(child.source())),
        _ => false,
    }
}

fn check_multiline<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let children: Vec<_> = node.child_nodes().collect();
    if !cx.config.truthy("ConsistentQuotesInMultiline")
        || node.is_heredoc()
        || !children
            .iter()
            .all(|child| child.is_any(&[Kind::Str, Kind::Dstr]))
    {
        return;
    }
    let Some(styles) = quote_styles(node, &children) else {
        cx.abort();
        return;
    };
    if let [style] = styles[..] {
        if is_multiline_offense(cx, &children, style) {
            cx.add(node, message(cx), |_| {});
        }
    } else {
        cx.add(node, "Inconsistent quote style.", |_| {});
    }
    cx.ignore_node(node);
}

impl<'a> Cop<'a> for StringLiterals {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        match node.kind() {
            Kind::Dstr => check_multiline(cx, node),
            Kind::Regexp => cx.ignore_node(node),
            _ => {
                if node.loc_begin().is_some()
                    && is_wrong_quotes(cx, node.source())
                    && !is_inside_interpolation(node)
                    && !cx.is_part_of_ignored_node(node)
                {
                    cx.add(node, message(cx), |fix| correct_quotes(cx, fix, node));
                }
            }
        }
    }
}
