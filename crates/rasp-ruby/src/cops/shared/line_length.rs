use crate::cop::Cx;
use crate::source::RubyStr;
use crate::util::signed;

#[must_use]
pub fn indentation_difference(cx: &Cx<'_>, line: &str) -> i64 {
    let tabs = line.len() - line.trim_start_matches('\t').len();
    if tabs == 0 || tabs == line.len() {
        return 0;
    }
    let width = cx
        .all
        .for_cop("Layout/IndentationStyle")
        .int("IndentationWidth")
        .unwrap_or_else(|| signed(cx.indentation_width()));
    signed(tabs) * (width - 1)
}

#[must_use]
pub fn line_length(cx: &Cx<'_>, line: &str) -> i64 {
    signed(line.char_len()) + indentation_difference(cx, line)
}
