use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["split"],
    autocorrect: true,
    make: |_| Box::new(RedundantSplitRegexpArgument),
    ..CopDef::new("Performance/RedundantSplitRegexpArgument")
};

struct RedundantSplitRegexpArgument;

crate::regexes! {
    DETERMINISTIC = r#"\A(?:[\w\s\-,"'!#%&<>=;:`~/]|\\[^AbBdDgGhHkpPRwWXsSzZ0-9])+\Z"#;
}

fn replacement(content: &str) -> String {
    let mut text = String::new();
    let mut chars = content.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            text.push(c);
            continue;
        }
        let Some(escaped) = chars.next() else { break };
        if matches!(escaped, 'n' | '"' | '\'' | '\\' | 't' | 'b' | 'f' | 'r') {
            text.push('\\');
        }
        text.push(escaped);
    }
    text
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let [regexp] = node.arguments()[..] else {
        return None;
    };
    node.receiver()?;
    if !regexp.is(Kind::Regexp) || regexp.has_regexp_option("i") {
        return None;
    }
    let content = regexp.regexp_content();
    if content != " " && DETERMINISTIC.is_match(regexp.source()) {
        cx.add(regexp, "Use string as argument instead of regexp.", |fix| {
            fix.replace(regexp, format!("\"{}\"", replacement(&content)));
        });
    }
    Some(())
}

impl<'a> Cop<'a> for RedundantSplitRegexpArgument {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
