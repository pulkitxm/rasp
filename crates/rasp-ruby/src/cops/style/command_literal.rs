use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Xstr],
    autocorrect: true,
    make: |_| Box::new(CommandLiteral),
    ..CopDef::new("Style/CommandLiteral")
};

struct CommandLiteral;

fn preferred_delimiters(cx: &Cx<'_>) -> Option<(String, String)> {
    let delimiters = cx
        .all
        .for_cop("Style/PercentLiteralDelimiters")
        .map("PreferredDelimiters")?;
    let pair = delimiters
        .get("%x")
        .and_then(|value| value.as_str())
        .or_else(|| delimiters.get("default")?.as_str())?;
    let mut chars = pair.chars().map(String::from);
    Some((
        chars.next().unwrap_or_default(),
        chars.next().unwrap_or_default(),
    ))
}

impl<'a> Cop<'a> for CommandLiteral {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (false, Some(begin), Some(end)) = (node.is_heredoc(), node.loc_begin(), node.loc_end())
        else {
            return;
        };
        let has_backtick = cx
            .range(begin.end_pos(), end.begin_pos())
            .source()
            .contains('`');
        let is_backtick_disallowed = has_backtick && !cx.config.truthy("AllowInnerBackticks");
        let is_backtick_literal = begin.is("`");
        let prefers_backticks = !is_backtick_disallowed
            && match cx.style() {
                "backticks" => true,
                "mixed" => node.is_single_line(),
                _ => false,
            };
        if prefers_backticks == is_backtick_literal {
            return;
        }
        let message = if prefers_backticks {
            "Use backticks around command string."
        } else {
            "Use `%x` around command string."
        };
        cx.add(node, message, |fix| {
            if has_backtick {
                return;
            }
            if !is_backtick_literal {
                fix.replace(begin, "`");
                fix.replace(end, "`");
            } else if let Some((left, right)) = preferred_delimiters(cx) {
                fix.replace(begin, format!("%x{left}"));
                fix.replace(end, right);
            } else {
                cx.abort();
            }
        });
    }
}
