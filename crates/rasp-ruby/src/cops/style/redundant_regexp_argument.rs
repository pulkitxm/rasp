use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::meaning::fingerprint;
use crate::parse::parse;
use crate::source::Source;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Csend, Kind::Send],
    methods: &[
        "byteindex",
        "byterindex",
        "gsub",
        "gsub!",
        "partition",
        "rpartition",
        "scan",
        "split",
        "start_with?",
        "sub",
        "sub!",
    ],
    autocorrect: true,
    make: |_| Box::new(RedundantRegexpArgument),
    ..CopDef::new("Style/RedundantRegexpArgument")
};

crate::regexes! {
    DETERMINISTIC = r#"\A(?:[\w\s\-,"'!#%&<>=;:`~/]|\\[^AbBdDgGhHkpPRwWXsSzZ0-9])+\Z"#;
    UNESCAPED_QUOTE = r"(?<!\\)((?:\\\\)*)'";
    ESCAPED_SPACE = r"\A\\(?: |x20|u0020|u\{0*20\})\z";
    INTERPOLATION_LIKE = r"#(?=[{$@])";
}

const SPECIAL: &str = "acCefMn\"'\\tbruvx01234567";

struct RedundantRegexpArgument;

fn elements(content: &str) -> Vec<(bool, char)> {
    let mut out = Vec::new();
    let mut chars = content.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push((false, c));
        } else if let Some(escaped) = chars.next() {
            out.push((true, escaped));
        }
    }
    out
}

fn string_content(elements: &[(bool, char)]) -> String {
    let mut out = String::new();
    for &(is_escaped, c) in elements {
        if is_escaped && SPECIAL.contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn preferred_argument(cx: &Cx<'_>, elements: &[(bool, char)]) -> String {
    let text = string_content(elements);
    if text.contains('"') {
        let text = text.replace('\'', "\\'").replace("\\\"", "\"");
        format!("'{text}'")
    } else if text.contains("\\'") {
        let text = UNESCAPED_QUOTE.replace_all(&text, |found| format!("{}\\'", &found[1]));
        format!("'{text}'")
    } else if text.contains('\'') {
        format!("'{}'", text.replace('\'', "\\'"))
    } else if text.contains('\\') || is_double_quotes_enforced(cx) {
        let text = INTERPOLATION_LIKE.replace_all(&text, |_| "\\#".to_owned());
        format!("\"{text}\"")
    } else {
        format!("'{text}'")
    }
}

fn is_double_quotes_enforced(cx: &Cx<'_>) -> bool {
    let quotes = cx.all.for_enabled_cop("Style/StringLiterals");
    quotes.str("EnforcedStyle") == Some("double_quotes")
}

fn meaning(cx: &Cx<'_>, literal: String) -> Option<u64> {
    let source = Source::new(cx.path(), literal);
    let parsed = parse(&source, cx.ruby);
    parsed.is_valid().then(|| fingerprint(parsed.tree.root()))
}

fn is_exact(cx: &Cx<'_>, elements: &[(bool, char)], literal: &str) -> bool {
    if literal.starts_with('"') || !literal.contains('\\') {
        return true;
    }
    let expected: String = elements
        .iter()
        .map(|&(is_escaped, c)| match c {
            '"' | '#' => format!("\\{c}"),
            '\'' => c.to_string(),
            _ => string_content(&[(is_escaped, c)]),
        })
        .collect();
    let expected = meaning(cx, format!("\"{expected}\""));
    expected.is_some() && meaning(cx, literal.to_owned()) == expected
}

impl<'a> Cop<'a> for RedundantRegexpArgument {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(regexp) = node.first_argument().filter(|n| n.is(Kind::Regexp)) else {
            return;
        };
        let has_options = regexp
            .last_child()
            .node()
            .is_some_and(|options| options.child_count() > 0);
        let content = regexp.regexp_content();
        if has_options || content == " " || !DETERMINISTIC.is_match(regexp.source()) {
            return;
        }
        let elements = elements(&content);
        let prefer = preferred_argument(cx, &elements);
        let message = format!(
            "Use string `{prefer}` as argument instead of regexp `{}`.",
            regexp.source()
        );
        cx.add(regexp, message, |fix| {
            let splits_at_any_space =
                cx.keeps_code() && node.is_method("split") && ESCAPED_SPACE.is_match(&content);
            if !splits_at_any_space && is_exact(cx, &elements, &prefer) {
                fix.replace(regexp, &prefer);
            }
        });
    }
}
