use std::borrow::Cow;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::description::{
    description_text, is_delimited, is_replaceable_with, keeps_code, without_outer_chars,
};
use crate::cops::rspec::wording::in_present_tense;
use crate::kind::Kind;
use crate::source::{Range, RubyStr};
use crate::util::str_text;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(ExampleWording),
    ..CopDef::new("RSpec/ExampleWording")
};

struct ExampleWording;

crate::regexes! {
    SHOULD = r"\Ashould(?:n't|n’t)?\b", "i";
    WILL = r"\A(?:will|won't|won’t)\b", "i";
    IT = r"\Ait ", "i";
}

fn first_text<'a>(node: Node<'a>) -> Option<Cow<'a, str>> {
    match node.kind() {
        Kind::Str => Some(str_text(node)),
        Kind::Dstr => node
            .node(0)
            .filter(|first| first.is(Kind::Str))
            .map(str_text),
        _ => None,
    }
}

fn normalized(text: &str) -> String {
    let mut squeezed = String::new();
    for c in text.strip_ws().chars() {
        if c != ' ' || !squeezed.ends_with(' ') {
            squeezed.push(c);
        }
    }
    squeezed.to_lowercase()
}

fn inner_range(node: Node<'_>) -> Range<'_> {
    match (node.loc_begin(), node.loc_end()) {
        (Some(begin), Some(end)) if is_delimited(node) => begin.end().with_end(end.begin_pos()),
        _ => without_outer_chars(node),
    }
}

fn reworded(cx: &Cx<'_>, node: Node<'_>) -> Option<String> {
    let text = if is_delimited(node) {
        Cow::Borrowed(inner_range(node).source())
    } else {
        description_text(node)
    };
    let new = if SHOULD.is_match(&text) || WILL.is_match(&text) {
        let ignored = cx.config.strings("IgnoredWords");
        in_present_tense(&text, &ignored, cx.config.map("CustomTransform"))
    } else {
        IT.replace_all(&text, |_| String::new())
    };
    let is_safe = if is_delimited(node) {
        keeps_code(node, &new)
    } else {
        is_replaceable_with(node, &new)
    };
    is_safe.then_some(new)
}

fn problem(text: &str) -> Option<&'static str> {
    if SHOULD.is_match(text) {
        Some("Do not use should when describing your tests.")
    } else if WILL.is_match(text) {
        Some("Do not use the future tense when describing your tests.")
    } else if IT.is_match(text) {
        Some("Do not repeat 'it' when describing your tests.")
    } else {
        None
    }
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let call = node
        .send_node()
        .filter(|call| call.is(Kind::Send) && call.is_method("it"))?;
    let description = call.first_argument()?;
    let range = inner_range(description);
    if let Some(message) = problem(&first_text(description)?) {
        cx.add(range, message, |fix| {
            if !description.is_heredoc()
                && let Some(text) = reworded(cx, description)
            {
                fix.replace(range, text);
            }
        });
        return None;
    }
    let text = normalized(&description_text(description));
    let disallowed = cx.config.strings("DisallowedExamples");
    if disallowed.iter().any(|example| normalized(example) == text) {
        cx.offense(range, "Your example description is insufficient.");
    }
    Some(())
}

impl<'a> Cop<'a> for ExampleWording {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
