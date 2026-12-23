use super::is_result_used;
use super::last_match::LastMatch;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::literal_regexp;
use crate::kind::Kind;
use crate::source::Range;
use crate::util::to_string_literal;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["gsub", "gsub!"],
    autocorrect: true,
    make: |_| Box::new(Squeeze::default()),
    ..CopDef::new("Performance/Squeeze")
};

#[derive(Default)]
struct Squeeze {
    last_match: LastMatch,
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>, last_match: &LastMatch) -> Option<()> {
    let receiver = node.receiver()?;
    let [pattern, replacement] = node.arguments()[..] else {
        return None;
    };
    let pattern = literal_regexp::text(pattern)?.strip_suffix('+')?;
    let repeated = literal_regexp::single(pattern)?;
    if !replacement.is(Kind::Str) || replacement.str_value() != Some(&repeated) {
        return None;
    }
    let current = node.method_name();
    let better = if current == "gsub" {
        "squeeze"
    } else {
        "squeeze!"
    };
    cx.add(
        node.loc_selector()?,
        format!("Use `{better}` instead of `{current}`."),
        |fix| {
            let changes_result = node.is_bang_method() && is_result_used(node);
            if cx.keeps_code() && (changes_result || last_match.may_be_read(node, cx)) {
                return;
            }
            let dot = node.loc_dot().map_or("", Range::source);
            let text = to_string_literal(&repeated);
            fix.replace(node, format!("{}{dot}{better}({text})", receiver.source()));
        },
    );
    Some(())
}

impl<'a> Cop<'a> for Squeeze {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx, &self.last_match);
    }
}
