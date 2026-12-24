use super::last_match::LastMatch;
use crate::ast::Node;
use crate::cop::Cx;
use crate::cops::shared::literal_regexp;
use crate::kind::Kind;
use crate::source::Range;
use crate::util::to_string_literal;

pub(super) type Strip = fn(&Cx<'_>, &str) -> Option<String>;

pub(super) fn check<'a>(
    node: Node<'a>,
    cx: &Cx<'a>,
    last_match: &LastMatch,
    better: &str,
    strip: Strip,
) -> Option<()> {
    let receiver = node.receiver()?;
    let [pattern, replacement] = node.arguments()[..] else {
        return None;
    };
    let affix = strip(cx, literal_regexp::text(pattern)?)?;
    if !replacement.is(Kind::Str) || replacement.str_value() != Some("") {
        return None;
    }
    let bang = if node.is_bang_method() { "!" } else { "" };
    let current = node.method_name();
    cx.add(
        node.loc_selector()?,
        format!("Use `{better}{bang}` instead of `{current}`."),
        |fix| {
            if cx.keeps_code() && last_match.may_be_read(node, cx) {
                return;
            }
            let dot = node.loc_dot().map_or("", Range::source);
            let (receiver, affix) = (receiver.source(), to_string_literal(&affix));
            fix.replace(node, format!("{receiver}{dot}{better}{bang}({affix})"));
        },
    );
    Some(())
}
