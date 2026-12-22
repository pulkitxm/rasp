use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::parse::parse;
use crate::source::{RubyStr, Source};
use crate::util::contents_range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Array],
    autocorrect: true,
    make: |_| Box::new(PercentStringArray),
    ..CopDef::new("Lint/PercentStringArray")
};

struct PercentStringArray;

const MSG: &str = "Within `%w`/`%W`, quotes and ',' are unnecessary and may be unwanted in the \
                   resulting strings.";
const MSG_SPLIT_STRING: &str = "Within `%w`/`%W`, quoted strings are split at whitespace; use an \
                                array literal instead.";

crate::regexes! {
    QUOTES_OR_COMMA = r#",$|^'.*'$|^".*"$"#;
    ALPHANUMERIC = "[[:alnum:]]";
    LEADING_QUOTE = r#"^['"]"#;
    TRAILING_QUOTE = r#"['"]?,?$"#;
}

fn unclosed_quote(source: &str) -> Option<char> {
    let quote = source.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    (source.char_len() > 1 && !source.ends_with(quote)).then_some(quote)
}

fn closes(source: &str, quote: char) -> bool {
    source.ends_with(quote) && (source.len() == 1 || !source.starts_with(quote))
}

fn has_split_string(node: Node<'_>) -> bool {
    let sources: Vec<_> = node
        .child_nodes()
        .map(|value| {
            let source = value.source();
            source.strip_suffix(',').unwrap_or(source)
        })
        .collect();
    sources.iter().enumerate().any(|(index, source)| {
        unclosed_quote(source).is_some_and(|quote| {
            sources
                .iter()
                .skip(index + 1)
                .any(|rest| closes(rest, quote))
        })
    })
}

fn array_literal(cx: &Cx<'_>, node: Node<'_>) -> Option<String> {
    let text = format!("[{}]", contents_range(node)?.source());
    let source = Source::new(cx.path(), text);
    let parsed = parse(&source, cx.ruby);
    let is_string_array = parsed.error.is_none()
        && parsed.comments.is_empty()
        && parsed.tree.root().is_some_and(|root| {
            root.is(Kind::Array)
                && root.child_nodes().all(|child| {
                    child.is_any(&[Kind::Str, Kind::Dstr]) && child.loc_begin().is_some()
                })
        });
    is_string_array.then(|| source.raw.clone())
}

fn has_quotes_or_comma(value: Node<'_>) -> bool {
    value.child(0).bytes().is_some_and(|bytes| {
        let text = String::from_utf8_lossy(bytes);
        ALPHANUMERIC.is_match(&text) && QUOTES_OR_COMMA.is_match(&text)
    })
}

impl<'a> Cop<'a> for PercentStringArray {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.is_percent_literal_of("wW") {
            return;
        }
        if has_split_string(node) {
            cx.add(node, MSG_SPLIT_STRING, |fix| {
                if let Some(text) = array_literal(cx, node) {
                    fix.replace(node, text);
                }
            });
        } else if node.child_nodes().any(has_quotes_or_comma) {
            cx.add(node, MSG, |fix| {
                for value in node.child_nodes() {
                    let source = value.source();
                    if let Some(found) = TRAILING_QUOTE.find(source) {
                        fix.remove_trailing(value, found.as_str().len());
                    }
                    if LEADING_QUOTE.is_match(source) {
                        fix.remove_leading(value, 1);
                    }
                }
            });
        }
    }
}
