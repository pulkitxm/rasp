use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::{Range, RubyStr, is_space};
use crate::util::{Space, signed, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    autocorrect: true,
    incompatible: &["Layout/BlockAlignment", "Style/BlockDelimiters"],
    make: |_| Box::new(SpaceInsideBlockBraces),
    ..CopDef::new("Layout/SpaceInsideBlockBraces")
};

struct SpaceInsideBlockBraces;

fn report<'a>(cx: &Cx<'a>, begin: usize, end: usize, message: &str) {
    if begin >= end {
        return;
    }
    let range = cx.range(begin, end);
    cx.add(range, message, |fix| match range.source() {
        text if text.contains(is_space) => fix.remove(range),
        "{}" => fix.replace(range, "{ }"),
        "{|" => fix.replace(range, "{ |"),
        _ => fix.insert_before(range, " "),
    });
}

fn check_left<'a>(cx: &Cx<'a>, node: Node<'a>, left: Range<'a>, inner: &str) {
    let pipe = node
        .args_node()
        .and_then(Node::loc_begin)
        .filter(|begin| begin.is("|"));
    let is_spaced = inner.starts_with(is_space);
    if let Some(pipe) = pipe {
        let requires_space = cx.config.truthy("SpaceBeforeBlockParameters");
        if is_spaced && !requires_space {
            let message = "Space between { and | detected.";
            report(cx, left.end_pos(), pipe.begin_pos(), message);
        } else if requires_space && left.end_pos() == pipe.begin_pos() {
            let message = "Space between { and | missing.";
            report(cx, left.begin_pos(), pipe.end_pos(), message);
        }
    } else if !is_spaced {
        if cx.is_style("space") {
            let message = "Space missing inside {.";
            report(cx, left.end_pos(), left.end_pos() + 1, message);
        }
    } else if cx.is_style("no_space") {
        let space = with_surrounding_space(left, Space::RIGHT);
        let is_before_comment = cx
            .comments
            .iter()
            .any(|comment| comment.range.begin_pos() == space.end_pos());
        if !space.source().contains('\n') && !is_before_comment {
            let message = "Space inside { detected.";
            report(cx, left.end_pos(), space.end_pos(), message);
        }
    }
}

fn check_right<'a>(cx: &Cx<'a>, node: Node<'a>, left: Range<'a>, right: Range<'a>, inner: &str) {
    if node.is_single_line() && !inner.ends_with(is_space) {
        if cx.is_style("space") {
            let message = "Space missing inside }.";
            report(cx, right.begin_pos(), right.end_pos(), message);
        }
        return;
    }
    let column = node.column();
    let last_spaces = inner
        .trim_end_matches('\n')
        .rsplit('\n')
        .next()
        .map_or(0, |line| line.matches(' ').count());
    let is_aligned = left.line() != right.line()
        && (column == right.column()
            || column == last_spaces
            || (right.begins_its_line() && right.column() == left.source_line().indentation()));
    if is_aligned || !cx.is_style("no_space") {
        return;
    }
    let space = with_surrounding_space(right, Space::LEFT);
    let mut begin = signed(space.begin_pos());
    let mut end = signed(right.begin_pos());
    if space.source().contains('\n') {
        begin = end - (signed(right.column()) - signed(column));
    }
    let last_line = inner.rsplit('\n').next().unwrap_or(inner);
    if last_line.trim_start_matches(is_space) == "]" {
        end -= 1;
        begin = end - (signed(last_spaces) - signed(column));
    }
    if let (Ok(begin), Ok(end)) = (usize::try_from(begin), usize::try_from(end)) {
        report(cx, begin, end, "Space inside } detected.");
    }
}

impl<'a> Cop<'a> for SpaceInsideBlockBraces {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(left), Some(right)) = (node.loc_begin(), node.loc_end()) else {
            return;
        };
        if node.is_keywords() || (node.body().is_none() && node.is_multiline()) {
            return;
        }
        let empty_style = cx.config.str("EnforcedStyleForEmptyBraces");
        let inner = cx.range(left.end_pos(), right.begin_pos());
        if inner.is_empty() {
            if empty_style == Some("space") {
                let message = "Space missing inside empty braces.";
                report(cx, left.begin_pos(), right.end_pos(), message);
            }
        } else if !inner.source().is_blank() {
            check_left(cx, node, left, inner.source());
            check_right(cx, node, left, right, inner.source());
        } else if empty_style == Some("no_space") {
            let message = "Space inside empty braces detected.";
            report(cx, inner.begin_pos(), inner.end_pos(), message);
        }
    }
}
