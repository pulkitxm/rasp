use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::RubyStr;
use crate::util::{inspect, is_double_quotes_required, to_string_literal};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Sym],
    autocorrect: true,
    make: |_| Box::new(QuotedSymbols),
    ..CopDef::new("Style/QuotedSymbols")
};

struct QuotedSymbols;

crate::regexes! {
    QUOTED = r#"\A:?(['"]).*?\1\z"#, "m";
    NEEDS_DOUBLE_QUOTES = r#"" | \\[^'\\] | \#[@{$]"#, "x";
    NEEDS_SINGLE_QUOTES = r#"" | (?<!\\)\\[aAbcdefkMnprsStuUxzZ0-7] | \#[@{$]"#, "x";
}

fn is_single_quotes(cx: &Cx<'_>) -> bool {
    if !cx.is_style("same_as_string_literals") {
        return cx.is_style("single_quotes");
    }
    let literals = "Style/StringLiterals";
    !cx.all.cop_enabled(literals)
        || cx.all.for_cop(literals).str("EnforcedStyle") == Some("single_quotes")
}

fn correct_quotes(is_single: bool, text: &str) -> String {
    if is_single {
        to_string_literal(text)
            .replace("\\\\", "\\")
            .replace("\\\"", "\"")
    } else {
        inspect(&text.replace("\\'", "'")).replace("\\\\", "\\")
    }
}

impl<'a> Cop<'a> for QuotedSymbols {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let source = node.source();
        if !QUOTED.is_match(source) {
            return;
        }
        let pair = node
            .parent()
            .filter(|pair| pair.is(Kind::Pair) && pair.node(0) == Some(node));
        let quoted = if pair.is_some() { source } else { &source[1..] };
        let is_single = is_single_quotes(cx);
        let is_wrong = if is_single {
            !is_double_quotes_required(quoted)
        } else {
            !NEEDS_DOUBLE_QUOTES.is_match(quoted) || !NEEDS_SINGLE_QUOTES.is_match(source)
        };
        if !is_wrong {
            return;
        }
        let message = if is_single {
            "Prefer single-quoted symbols when you don't need string interpolation or special symbols."
        } else {
            "Prefer double-quoted symbols unless you need single quotes to avoid extra backslashes for escaping."
        };
        let is_colon_key = pair.is_some_and(Node::is_colon);
        cx.add(node, message, |fix| {
            let (prefix, skipped) = if is_colon_key { ("", 1) } else { (":", 2) };
            let length = source.char_len().saturating_sub(skipped + 1);
            let text: String = source.chars().skip(skipped).take(length).collect();
            fix.replace(
                node,
                format!("{prefix}{}", correct_quotes(is_single, &text)),
            );
        });
    }
}
