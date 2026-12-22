use crate::ast::Node;
use crate::cop::Cx;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr, is_space};
use crate::util::{column_offset_between, extract_rhs};

#[must_use]
pub fn start_line_range(node: Node<'_>) -> Range<'_> {
    let range = node.range();
    let line = range.src.line_range(range.line());
    let text = line.source();
    let begin = line.begin_pos() + text.indentation();
    let end = line.begin_pos() + text.trim_end_matches(is_space).char_len();
    range.src.range(begin, end)
}

#[must_use]
pub fn is_variable_alignment(whole: Range<'_>, rhs: Node<'_>, style: &str) -> bool {
    style != "keyword" && rhs.first_line() <= whole.line()
}

pub fn check_end_kw_alignment<'a>(
    cx: &Cx<'a>,
    node: Node<'a>,
    align_ranges: &[(&str, Range<'a>)],
    fix: impl FnOnce(&mut Corrector<'a>, &str),
) {
    let (false, Some(end)) = (cx.is_ignored_node(node), node.loc_end()) else {
        return;
    };
    let style = cx.config.str("EnforcedStyleAlignWith").unwrap_or_default();
    let Some(&(_, range)) = align_ranges.iter().find(|(name, _)| *name == style) else {
        return;
    };
    if range.same_line(end) || column_offset_between(range, end) == 0 {
        return;
    }
    let message = format!(
        "`end` at {}, {} is not aligned with `{}` at {}, {}.",
        end.line(),
        end.column(),
        range.source(),
        range.line(),
        range.column()
    );
    cx.add(end, message, |corrector| fix(corrector, style));
}

#[must_use]
pub fn assignment_base<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<(Node<'a>, Node<'a>)> {
    let rhs = extract_rhs(node)?.first_part_of_call_chain()?;
    let style = cx
        .all
        .for_cop("Layout/EndAlignment")
        .str("EnforcedStyleAlignWith")
        .unwrap_or("keyword");
    let base = if is_variable_alignment(node.range(), rhs, style) {
        node
    } else {
        rhs
    };
    Some((rhs, base))
}
