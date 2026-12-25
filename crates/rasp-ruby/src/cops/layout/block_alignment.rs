use crate::alignment::{leading_whitespace, line_prefix};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr, is_space};
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    autocorrect: true,
    make: |_| Box::new(BlockAlignment),
    ..CopDef::new("Layout/BlockAlignment")
};

struct BlockAlignment;

fn alignment_style<'a>(cx: &Cx<'a>) -> &'a str {
    cx.config.str("EnforcedStyleAlignWith").unwrap_or_default()
}

fn is_align_target(node: Node<'_>, child: Node<'_>) -> bool {
    node.is_assignment()
        || node.is_any_def()
        || node.is_any(&[Kind::Splat, Kind::And, Kind::Or])
        || (node.is(Kind::Send)
            && (node.is_method("<<")
                || (!node.is_method("[]") && node.receiver().is_some_and(|r| r.same(child)))))
}

fn left_side(mut node: Node<'_>) -> Node<'_> {
    while let Some(lhs) = node
        .lhs()
        .filter(|_| node.is_any(&[Kind::OpAsgn, Kind::Masgn]))
    {
        node = lhs;
    }
    node
}

fn block_start(block: Node<'_>) -> Node<'_> {
    let mut node = block;
    while let Some(parent) = node.parent().filter(|parent| {
        (parent.first_line() == node.first_line() || parent.is(Kind::Masgn))
            && is_align_target(*parent, node)
    }) {
        node = parent;
    }
    left_side(node)
}

fn line_start(block: Node<'_>) -> Node<'_> {
    let start = block_start(block);
    let outermost = start
        .ancestors()
        .filter(|ancestor| ancestor.first_line() == start.first_line())
        .last();
    left_side(outermost.unwrap_or(start))
}

fn is_inside_parentheses<'a>(cx: &Cx<'a>, block: Node<'a>, position: usize) -> bool {
    let start = block.begin_pos();
    if position <= start {
        return false;
    }
    let mut depth = 0;
    for token in cx
        .tokens_within(cx.range(start, position))
        .iter()
        .filter(|token| (start..position).contains(&(token.begin as usize)))
    {
        if token.is_left_parens() || token.is_left_bracket() {
            depth += 1;
        } else if token.is_right_parens() || token.is_right_bracket() {
            depth -= 1;
        }
    }
    depth > 0
}

fn do_line_anchor<'a>(cx: &Cx<'a>, block: Node<'a>, begin: Range<'a>) -> Range<'a> {
    let position = line_prefix(begin).begin_pos() + begin.source_line().indentation();
    let Some(send) = block.send_node() else {
        return begin;
    };
    let is_inside_argument = is_inside_parentheses(cx, block, position)
        && send
            .arguments()
            .into_iter()
            .chain(block.arguments())
            .any(|argument| (argument.begin_pos()..argument.end_pos()).contains(&position));
    if is_inside_argument {
        send.selector().unwrap_or_else(|| send.range())
    } else {
        begin
    }
}

fn describe(source: &str, line: usize, column: usize) -> String {
    let first = source.split('\n').next().unwrap_or_default();
    let first = first.strip_suffix('\r').unwrap_or(first);
    format!("`{first}` at {line}, {column}")
}

fn describe_range(range: Range<'_>) -> String {
    describe(range.source(), range.line(), range.column())
}

fn realign<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, end: Range<'a>, anchor: Range<'a>) {
    let is_block_style = alignment_style(cx) == "start_of_block";
    let line = anchor.source_line();
    if cx.is_using_tabs() && (is_block_style || anchor.begins_its_line()) {
        let whitespace = line_prefix(end);
        let indentation = leading_whitespace(line);
        if !whitespace.is(indentation) {
            fix.replace(whitespace, indentation);
        }
        return;
    }
    let column = if is_block_style {
        line.indentation()
    } else {
        anchor.column()
    };
    if column > end.column() {
        fix.insert_before(end, spaces(column - end.column()));
    } else if column < end.column() {
        let begin = end.begin_pos();
        fix.remove(cx.range(begin - (end.column() - column), begin));
    }
}

impl<'a> Cop<'a> for BlockAlignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(begin), Some(end)) = (node.loc_begin(), node.loc_end()) else {
            return;
        };
        if !end.begins_its_line() {
            return;
        }
        let style = alignment_style(cx);
        let start = if style == "start_of_line" {
            line_start(node).range()
        } else {
            block_start(node).range()
        };
        if start.column() == end.column() && style != "start_of_block" {
            return;
        }
        let anchor = do_line_anchor(cx, node, begin);
        let line = anchor.source_line();
        let column = line.indentation();
        let is_permitted = column == end.column()
            || (style == "either" && begin.source_line().indentation() == end.column());
        if is_permitted && style != "start_of_line" {
            return;
        }
        let do_line = describe(line.trim_start_matches(is_space), anchor.line(), column);
        let mut preferred = if style == "start_of_block" {
            do_line.clone()
        } else {
            describe_range(start)
        };
        if style == "either" && (start.line(), start.column()) != (anchor.line(), column) {
            preferred = format!("{preferred} or {do_line}");
        }
        let message = format!("{} is not aligned with {preferred}.", describe_range(end));
        cx.add(end, message, |fix| {
            let target = if style == "start_of_block" {
                anchor
            } else {
                line_start(node).range()
            };
            realign(cx, fix, end, target);
        });
    }
}
