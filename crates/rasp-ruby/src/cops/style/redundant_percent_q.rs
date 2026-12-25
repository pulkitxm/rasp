use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::is_double_quotes_required;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Str, Kind::Dstr],
    autocorrect: true,
    incompatible: &["Style/RedundantStringEscape"],
    make: |_| Box::new(RedundantPercentQ),
    ..CopDef::new("Style/RedundantPercentQ")
};

crate::regexes! {
    INTERPOLATION = r"#\{.+\}";
    ESCAPE = r"\\.";
    ESCAPED_QUOTE = r#"(?<!\\)(?:\\\\)*\\""#;
    UNESCAPED_QUOTE = r#"(?<!\\)(?:\\\\)*""#;
}

struct RedundantPercentQ;

fn is_acceptable_q(source: &str) -> bool {
    (source.contains('\'') && INTERPOLATION.is_match(source))
        || ESCAPE
            .find_iter(source)
            .any(|escape| escape.as_str() != r"\\")
}

fn is_acceptable_capital_q(node: Node<'_>) -> bool {
    let source = node.source();
    source.contains('"')
        && (INTERPOLATION.is_match(source)
            || (node.is(Kind::Str) && is_double_quotes_required(source))
            || (ESCAPED_QUOTE.is_match(source) && UNESCAPED_QUOTE.is_match(source)))
}

fn is_double_quoted(source: &str, is_capital: bool) -> bool {
    source.contains('\'')
        || (is_capital && (!source.contains('"') || ESCAPED_QUOTE.is_match(source)))
}

impl<'a> Cop<'a> for RedundantPercentQ {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(begin), Some(end)) = (node.loc_begin(), node.loc_end()) else {
            return;
        };
        let source = node.source();
        let is_capital = source.starts_with("%Q");
        if !is_capital && !source.starts_with("%q")
            || (source.contains('\'') && source.contains('"'))
            || (is_capital && is_acceptable_capital_q(node))
            || (!is_capital && is_acceptable_q(source))
        {
            return;
        }
        let (kind, extra) = if is_capital {
            ("%Q", ", or for dynamic strings that contain double quotes")
        } else {
            ("%q", "")
        };
        let message = format!(
            "Use `{kind}` only for strings that contain both single quotes and double quotes{extra}."
        );
        cx.add(node, message, |fix| {
            let quote = if is_double_quoted(source, is_capital) {
                "\""
            } else {
                "'"
            };
            fix.replace(begin, quote);
            fix.replace(end, quote);
        });
    }
}
