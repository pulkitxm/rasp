use std::borrow::Cow;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::literal_regexp;
use crate::kind::Kind;
use crate::source::Range;
use crate::source::RubyStr;
use crate::util::to_string_literal;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["gsub", "gsub!"],
    autocorrect: true,
    make: |_| Box::new(StringReplacement),
    ..CopDef::new("Performance/StringReplacement")
};

crate::patterns! {
    CONSTRUCTOR = r"(send (const nil? :Regexp) {:new :compile} $_)";
}

struct StringReplacement;

fn pattern_text(pattern: Node<'_>) -> Option<Cow<'_, str>> {
    if pattern.is(Kind::Str) {
        return pattern.str_value().map(Cow::Borrowed);
    }
    let regexp = CONSTRUCTOR
        .captures(pattern)
        .map_or(Some(pattern), |found| found[0].node())?;
    let text = if regexp.is(Kind::Str) {
        regexp.str_value()?
    } else {
        literal_regexp::text(regexp)?
    };
    literal_regexp::whole(text).map(Cow::Owned)
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let [pattern, replacement] = node.arguments()[..] else {
        return None;
    };
    let old = pattern_text(pattern).filter(|old| old.char_len() == 1)?;
    let new = replacement
        .str_value()
        .filter(|_| replacement.is(Kind::Str))?;
    if new.char_len() > 1 {
        return None;
    }
    let bang = if node.is_bang_method() { "!" } else { "" };
    let method = if new.is_empty() { "delete" } else { "tr" };
    let selector = node.loc_selector()?;
    cx.add(
        selector.with_end(node.end_pos()),
        format!("Use `{method}{bang}` instead of `{}`.", node.method_name()),
        |fix| {
            if cx.keeps_code() {
                return;
            }
            fix.replace(selector, format!("{method}{bang}"));
            if !pattern.is(Kind::Str) {
                fix.replace(pattern, to_string_literal(&old));
            }
            if new.is_empty() {
                let end = node.loc_end().map_or("", Range::source);
                fix.replace(cx.range(pattern.end_pos(), node.end_pos()), end);
            }
        },
    );
    Some(())
}

impl<'a> Cop<'a> for StringReplacement {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
