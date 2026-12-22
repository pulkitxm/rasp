use std::collections::HashSet;

use crate::alignment::{Base, bad_alignments, correct};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::hash_alignment_styles::is_separator_enforced;
use crate::kind::Kind;
use crate::source::{Range, RubyStr};
use crate::util::{display_column, is_comment_line, signed};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend, Kind::Super],
    autocorrect: true,
    incompatible: &["Layout/ArgumentAlignment", "Layout/HashAlignment"],
    make: |cx| Box::new(FirstArgumentIndentation::new(cx)),
    ..CopDef::new("Layout/FirstArgumentIndentation")
};

struct FirstArgumentIndentation {
    comment_lines: HashSet<usize>,
    is_fixed: bool,
}

fn is_inner_call(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let is_eligible = |parent: &Node<'_>| {
        parent.is_call()
            && !parent.is_method("[]=")
            && (parent.is_parenthesized()
                || !cx.is_style("special_for_inner_method_call_in_parentheses"))
    };
    match cx.style() {
        "consistent" => false,
        "consistent_relative_to_receiver" => true,
        _ => node
            .parent()
            .filter(is_eligible)
            .is_some_and(|parent| node.begin_pos() > parent.begin_pos()),
    }
}

fn base_range<'a>(node: Node<'a>, argument: Node<'a>) -> Range<'a> {
    let start = node
        .parent()
        .filter(|parent| parent.is_any(&[Kind::Splat, Kind::Kwsplat]))
        .unwrap_or(node);
    start.range().with_end(argument.begin_pos())
}

fn is_argument_alignment_applied(node: Node<'_>) -> bool {
    let arguments = node.arguments();
    node.is_call()
        && !node.is_method("[]=")
        && (arguments.len() >= 2
            || arguments
                .first()
                .is_some_and(|first| first.is(Kind::Hash) && first.pairs().len() >= 2))
}

fn top_level_send(mut node: Node<'_>) -> Node<'_> {
    while let Some(parent) = node.parent().filter(|parent| {
        parent.is(Kind::Send) && parent.receiver() == Some(node) && parent.loc_dot().is_some()
    }) {
        node = parent;
    }
    node
}

fn is_whole_chain_moved(cx: &Cx<'_>, node: Node<'_>, top: Node<'_>, delta: i64) -> bool {
    cx.is_style("special_for_inner_method_call_in_parentheses")
        && top
            .parent()
            .is_some_and(|outer| outer.is(Kind::Send) && outer.is_parenthesized())
        && signed(display_column(node.range())) < -delta
        && (top != node || top.loc_end().is_some_and(Range::begins_its_line))
}

fn message(cx: &Cx<'_>, node: Node<'_>, argument: Node<'_>) -> String {
    let text = base_range(node, argument).source().strip_ws();
    let base = if !text.contains('\n') && is_inner_call(cx, node) {
        format!("`{text}`")
    } else if text.lines().last().is_some_and(is_comment_line) {
        "the start of the previous line (not counting the comment)".to_owned()
    } else {
        "the start of the previous line".to_owned()
    };
    format!("Indent the first argument one step more than {base}.")
}

impl FirstArgumentIndentation {
    fn new(cx: &Cx<'_>) -> Self {
        Self {
            comment_lines: cx
                .comments
                .iter()
                .filter(|comment| comment.range.begins_its_line())
                .map(|comment| comment.line())
                .collect(),
            is_fixed: cx.is_fixed_indentation("Layout/ArgumentAlignment"),
        }
    }

    fn previous_code_indentation(&self, cx: &Cx<'_>, line: usize) -> usize {
        (1..line)
            .rev()
            .filter(|number| !self.comment_lines.contains(number))
            .map(|number| cx.line(number))
            .find(|text| !text.is_blank())
            .map_or(0, RubyStr::indentation)
    }

    fn base_indentation<'a>(&self, cx: &Cx<'a>, node: Node<'a>, argument: Node<'a>) -> usize {
        if !is_inner_call(cx, node) {
            return self.previous_code_indentation(cx, argument.first_line());
        }
        let range = base_range(node, argument);
        match range.source().strip_ws().matches('\n').count() {
            0 => display_column(range),
            breaks => self.previous_code_indentation(cx, range.line() + breaks + 1),
        }
    }

    fn is_conflicting<'a>(&self, cx: &Cx<'a>, node: Node<'a>, base: usize) -> bool {
        let method_line = node.selector().or_else(|| node.loc_begin());
        is_inner_call(cx, node)
            && is_argument_alignment_applied(node)
            && method_line.is_some_and(|range| range.source_line().indentation() != base)
    }

    fn target<'a>(&self, cx: &Cx<'a>, node: Node<'a>, argument: Node<'a>, delta: i64) -> Node<'a> {
        let top = top_level_send(node);
        if is_whole_chain_moved(cx, node, top, delta) {
            return top;
        }
        let is_aligned_elsewhere = argument.is(Kind::Hash)
            && !argument.is_braces()
            && self.is_fixed
            && is_argument_alignment_applied(node)
            && !is_separator_enforced(cx);
        argument
            .node(0)
            .filter(|_| is_aligned_elsewhere)
            .unwrap_or(argument)
    }
}

impl<'a> Cop<'a> for FirstArgumentIndentation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(argument) = node.first_argument() else {
            return;
        };
        if (node.is_operator_method() && !node.is_dot())
            || node.is_setter_method()
            || node.first_line() == argument.first_line()
        {
            return;
        }
        let base = self.base_indentation(cx, node, argument);
        if self.is_fixed
            && (!cx.all.cop_enabled("Layout/FirstMethodArgumentLineBreak")
                || self.is_conflicting(cx, node, base))
        {
            return;
        }
        let column = Base::Column(base + cx.indentation_width());
        bad_alignments(&[argument], column, |argument, delta| {
            if cx.has_offense_containing(argument.range()) {
                cx.offense(argument, "Bad indentation of the first argument.");
                return;
            }
            cx.add(argument, message(cx, node, argument), |fix| {
                correct(cx, fix, self.target(cx, node, argument, delta), delta);
            });
        });
    }
}
