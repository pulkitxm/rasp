use super::last_match::LastMatch;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["split"],
    autocorrect: true,
    make: |_| Box::new(RedundantSplitRegexpArgument::default()),
    ..CopDef::new("Performance/RedundantSplitRegexpArgument")
};

#[derive(Default)]
struct RedundantSplitRegexpArgument {
    last_match: LastMatch,
}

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
        if SPECIAL.contains(&escaped) {
            text.push('\\');
        }
        text.push(escaped);
    }
    text
}

const SPECIAL: &[char] = &['n', '"', '\'', '\\', 't', 'b', 'f', 'r'];

fn is_same_split(regexp: Node<'_>, text: &str) -> bool {
    let content = regexp.regexp_content();
    let mut chars = content.chars();
    let mut has_other_escapes = false;
    while let Some(c) = chars.next() {
        if c == '"' {
            return false;
        }
        has_other_escapes |= c == '\\'
            && chars
                .next()
                .is_some_and(|c| !SPECIAL.contains(&c) && !c.is_ascii_punctuation() && c != ' ');
    }
    !has_other_escapes
        && !regexp.has_regexp_option("x")
        && text != " "
        && !["#{", "#$", "#@"].iter().any(|mark| text.contains(mark))
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>, last_match: &LastMatch) -> Option<()> {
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
            let text = replacement(&content);
            let is_same = is_same_split(regexp, &text) && !last_match.may_be_read(node, cx);
            if is_same || !cx.keeps_code() {
                fix.replace(regexp, format!("\"{text}\""));
            }
        });
    }
    Some(())
}

impl<'a> Cop<'a> for RedundantSplitRegexpArgument {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx, &self.last_match);
    }
}
