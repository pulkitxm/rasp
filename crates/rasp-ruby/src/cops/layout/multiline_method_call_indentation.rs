use crate::alignment::correct;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::multiline_expression::{
    argument_in_method_call, assignment_ancestor, assignment_rhs, correct_indentation, is_grouped,
    is_grouping, keyword_ancestor, keyword_expression, left_hand_side, line_indentation,
    operation_description, validate_indentation_width,
};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::util::{is_within, signed};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    autocorrect: true,
    validate: |config| validate_indentation_width("Layout/MultilineMethodCallIndentation", config),
    make: |_| Box::new(MultilineMethodCallIndentation::default()),
    ..CopDef::new("Layout/MultilineMethodCallIndentation")
};

#[derive(Default)]
struct MultilineMethodCallIndentation {
    pair_column: Option<i64>,
}

struct Placement<'a> {
    base: Option<Range<'a>>,
    column: i64,
}

fn base_receiver(mut node: Node<'_>) -> Node<'_> {
    while let Some(receiver) = node.receiver() {
        node = receiver;
    }
    node
}

fn is_in_body(ancestor: Node<'_>, child: Node<'_>) -> bool {
    match ancestor.kind() {
        Kind::Block | Kind::Numblock | Kind::Itblock => {
            !ancestor.send_node().is_some_and(|send| send.same(child))
        }
        Kind::If => !ancestor.is_ternary(),
        Kind::Kwbegin | Kind::While | Kind::Until | Kind::For => true,
        _ => false,
    }
}

fn pair_ancestor(node: Node<'_>) -> Option<Node<'_>> {
    let mut child = node;
    for ancestor in node.ancestors() {
        if ancestor.is(Kind::Pair) {
            return Some(ancestor);
        }
        if is_grouping(node, ancestor) || is_in_body(ancestor, child) {
            return None;
        }
        child = ancestor;
    }
    None
}

fn unwrap_block(node: Node<'_>) -> Node<'_> {
    node.send_node().unwrap_or(node)
}

fn unwrapped_receiver(node: Node<'_>) -> Option<Node<'_>> {
    node.receiver().map(unwrap_block)
}

fn right_hand_side(node: Node<'_>) -> Option<Range<'_>> {
    let dot = node.loc_dot()?;
    match node.loc_selector() {
        Some(selector) if !node.is_double_colon() && dot.same_line(selector) => {
            Some(dot.join(selector))
        }
        Some(selector) => Some(selector),
        None if node.is_implicit_call() => Some(dot.join(node.loc_begin()?)),
        None => None,
    }
}

fn dot_with_method_name(node: Node<'_>) -> Option<Range<'_>> {
    let name = node.loc_selector().or_else(|| node.loc_begin())?;
    Some(node.loc_dot()?.join(name))
}

fn is_dotted(rhs: Range<'_>) -> bool {
    rhs.source().starts_with(['.', '&'])
}

fn first_dotted_call(node: Node<'_>) -> Option<Node<'_>> {
    base_receiver(node)
        .ancestors()
        .find(|ancestor| ancestor.loc_dot().is_some())
}

fn is_after_multiline_chain(pair: Node<'_>) -> bool {
    let Some(hash) = pair.parent() else {
        return false;
    };
    hash.parent().is_some_and(|call| {
        call.is_call()
            && call.receiver() != Some(hash)
            && call.loc_dot().is_some()
            && call.loc_selector().map(Range::line) != call.receiver().map(Node::first_line)
    })
}

fn after_multiline_block<'a>(first_call: Node<'a>, node: Node<'a>) -> Option<Range<'a>> {
    let block = first_call.block_node().filter(|b| b.is_multiline())?;
    let after = block
        .parent()
        .filter(|after| after.is_call() && after.loc_dot().is_some() && !after.same(node))?;
    dot_with_method_name(after)
}

fn first_dot_base<'a>(node: Node<'a>, rhs: Range<'a>) -> Option<Range<'a>> {
    let first_call = first_dotted_call(node).filter(|_| is_dotted(rhs))?;
    let dot = first_call.loc_dot()?;
    if first_call.same(node) {
        return None;
    }
    after_multiline_block(first_call, node).or_else(|| {
        let is_same_line = dot.line() == first_call.receiver()?.first_line();
        is_same_line
            .then(|| dot_with_method_name(first_call))
            .flatten()
    })
}

fn is_aligned_with_first_dot<'a>(node: Node<'a>, rhs: Range<'a>) -> bool {
    let Some(first_call) = first_dotted_call(node).filter(|_| is_dotted(rhs)) else {
        return false;
    };
    node.receiver() != Some(first_call)
        && first_call
            .loc_dot()
            .is_some_and(|dot| dot.line() == node.first_line() && dot.column() == rhs.column())
}

fn is_dot_on_last_line(call: Node<'_>, receiver: Node<'_>, kind: Kind) -> bool {
    receiver.is(kind)
        && call
            .loc_dot()
            .is_some_and(|dot| dot.line() == receiver.last_line())
}

fn receiver_base<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<Range<'a>> {
    let mut chain = unwrapped_receiver(node);
    while let Some(call) = chain.filter(|call| call.is_call()) {
        let receiver = unwrapped_receiver(call);
        if receiver.is_some_and(|receiver| {
            receiver.is(Kind::Hash) || is_dot_on_last_line(call, receiver, Kind::Begin)
        }) {
            let base = dot_with_method_name(call);
            if base.is_none() {
                cx.abort();
            }
            return base;
        }
        chain = receiver;
    }
    first_dotted_call(node)?.receiver().map(Node::range)
}

fn dot_right_above(node: Node<'_>) -> Option<Node<'_>> {
    let dot = node.loc_dot()?;
    node.ancestors().find(|ancestor| {
        ancestor
            .loc_dot()
            .is_some_and(|above| above.line() + 1 == dot.line() && above.column() == dot.column())
    })
}

fn leftmost_call_on_same_line<'a>(cx: &Cx<'a>, block: Node<'a>) -> Node<'a> {
    let mut current = unwrap_block(block);
    while let Some((receiver, dot)) = unwrapped_receiver(current)
        .filter(|receiver| receiver.is_call())
        .and_then(|receiver| Some((receiver, receiver.loc_dot()?)))
    {
        match current.loc_dot() {
            None => {
                cx.abort();
                break;
            }
            Some(own) if own.line() != dot.line() => break,
            Some(_) => current = receiver,
        }
    }
    current
}

fn block_chain_node<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<Node<'a>> {
    let receiver = node.receiver()?;
    if receiver.is_any_block() && receiver.is_single_line() {
        return Some(leftmost_call_on_same_line(cx, receiver));
    }
    if let Some(block) = node.block_node() {
        let dot = receiver.loc_dot().filter(|_| receiver.is_call())?;
        let inner = receiver.receiver()?;
        let is_continued =
            (inner.is(Kind::Begin) && block.is_single_line()) || dot.line() > inner.last_line();
        return is_continued.then_some(receiver);
    }
    let block = node.descendants().find(|n| n.is_any_block())?;
    if block.is_single_line() {
        None
    } else if receiver.is_call() {
        Some(receiver)
    } else {
        block.parent()
    }
}

fn first_call_node(node: Node<'_>) -> Option<Node<'_>> {
    let call = first_dotted_call(node)?;
    let base = base_receiver(call);
    let is_on_first_line = call.loc_dot()?.line() == call.first_line();
    (is_dot_on_last_line(call, base, Kind::Array)
        || (is_on_first_line && !is_dot_on_last_line(call, base, Kind::Begin)))
    .then_some(call)
}

fn semantic_base<'a>(cx: &Cx<'a>, node: Node<'a>, rhs: Range<'a>) -> Option<Range<'a>> {
    if !is_dotted(rhs) || argument_in_method_call(node, true).is_some() {
        return None;
    }
    let aligned = dot_right_above(node)
        .or_else(|| block_chain_node(cx, node))
        .or_else(|| first_call_node(node))?;
    Some(aligned.loc_dot()?.join(aligned.loc_selector()?))
}

fn operation_rhs(node: Node<'_>) -> Option<Node<'_>> {
    let receiver = node.receiver()?;
    receiver
        .ancestors()
        .filter(|ancestor| ancestor.is(Kind::Send) && ancestor.is_operator_method())
        .filter_map(Node::first_argument)
        .find(|argument| is_within(receiver.range(), argument.range()))
}

fn syntactic_base<'a>(node: Node<'a>, rhs: Range<'a>) -> Option<Range<'a>> {
    keyword_ancestor(node)
        .and_then(keyword_expression)
        .or_else(|| assignment_ancestor(node, rhs).and_then(assignment_rhs))
        .or_else(|| operation_rhs(node))
        .map(Node::range)
}

fn relative_indentation(cx: &Cx<'_>, node: Node<'_>) -> i64 {
    let width = signed(cx.indentation_width());
    node.parent()
        .and_then(|parent| {
            if parent.is_any_block() {
                parent.parent()
            } else {
                Some(parent)
            }
        })
        .filter(|parent| parent.is_any(&[Kind::Splat, Kind::Kwsplat]))
        .and_then(Node::loc_operator)
        .map_or(width, |operator| width - signed(operator.size()))
}

fn aligned_placement<'a>(
    cx: &Cx<'a>,
    node: Node<'a>,
    lhs: Node<'a>,
    rhs: Range<'a>,
    pair: Option<Node<'a>>,
) -> Option<Placement<'a>> {
    let base = if let Some(pair) = pair {
        let is_hash = base_receiver(node).is(Kind::Hash);
        if !is_hash && is_after_multiline_chain(pair) {
            return None;
        }
        let base = if is_hash {
            dot_with_method_name(first_dotted_call(node)?)?
        } else {
            first_dot_base(node, rhs).unwrap_or_else(|| lhs.range())
        };
        if is_aligned_with_first_dot(node, rhs) {
            return None;
        }
        base
    } else if is_grouped(node) {
        return None;
    } else {
        match semantic_base(cx, node, rhs).or_else(|| syntactic_base(node, rhs)) {
            Some(base) => base,
            None => return Some(indented_placement(cx, node, lhs)),
        }
    };
    Some(Placement {
        base: Some(base),
        column: signed(base.column()),
    })
}

fn indented_placement<'a>(cx: &Cx<'a>, node: Node<'a>, lhs: Node<'a>) -> Placement<'a> {
    Placement {
        base: None,
        column: line_indentation(lhs) + correct_indentation(cx, node),
    }
}

fn correct_block<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    block: Node<'a>,
    selector_line: usize,
    delta: i64,
) {
    let mut lines: Vec<_> = block
        .body()
        .map(|body| (body.first_line()..=body.last_line()).collect())
        .unwrap_or_default();
    let end = block.loc_end().map(Range::line);
    if !end.is_some_and(|end| lines.contains(&end)) {
        lines.extend(end);
    }
    lines.retain(|&line| line != selector_line);
    for line in std::iter::once(selector_line).chain(lines) {
        correct(cx, fix, cx.src.line_range(line), delta);
    }
}

impl MultilineMethodCallIndentation {
    fn placement<'a>(
        &mut self,
        cx: &Cx<'a>,
        node: Node<'a>,
        lhs: Node<'a>,
        rhs: Range<'a>,
    ) -> Option<Placement<'a>> {
        let pair = pair_ancestor(node);
        if cx.is_style("aligned") {
            return aligned_placement(cx, node, lhs, rhs, pair);
        }
        let is_relative = cx.is_style("indented_relative_to_receiver");
        if let Some(key) = pair.and_then(Node::key)
            && !is_relative
            && base_receiver(node).is(Kind::Hash)
        {
            let width = signed(cx.indentation_width());
            let column = signed(key.column()) + width;
            self.pair_column = Some(column);
            return Some(Placement {
                base: None,
                column: column + width,
            });
        }
        if pair.map_or_else(|| is_grouped(node), is_after_multiline_chain) {
            return None;
        }
        if !is_relative {
            return Some(indented_placement(cx, node, lhs));
        }
        let base = receiver_base(cx, node)?;
        Some(Placement {
            base: Some(base),
            column: signed(base.column()) + relative_indentation(cx, node),
        })
    }

    fn message<'a>(
        &self,
        cx: &Cx<'a>,
        node: Node<'a>,
        lhs: Node<'a>,
        rhs: Range<'a>,
        base: Option<Range<'a>>,
    ) -> String {
        let width = signed(cx.indentation_width());
        if let Some(base) = base {
            let source = base.source().split('\n').next().unwrap_or_default();
            let (rhs, line) = (rhs.source(), base.line());
            return if cx.is_style("aligned") {
                format!("Align `{rhs}` with `{source}` on line {line}.")
            } else {
                format!("Indent `{rhs}` {width} spaces more than `{source}` on line {line}.")
            };
        }
        let (from, expected) = match self.pair_column {
            Some(column) => (column, width),
            None => (line_indentation(lhs), correct_indentation(cx, node)),
        };
        format!(
            "Use {expected} (not {}) spaces for indenting {} spanning multiple lines.",
            signed(rhs.column()) - from,
            operation_description(node, rhs)
        )
    }
}

impl<'a> Cop<'a> for MultilineMethodCallIndentation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(receiver), Some(rhs)) = (node.receiver(), right_hand_side(node)) else {
            return;
        };
        if node.is_method("[]") || !rhs.begins_its_line() {
            return;
        }
        let lhs = left_hand_side(receiver);
        let Some(placement) = self.placement(cx, node, lhs, rhs) else {
            return;
        };
        let delta = placement.column - signed(rhs.column());
        if delta == 0 {
            return;
        }
        let message = self.message(cx, node, lhs, rhs, placement.base);
        cx.add(rhs, message, |fix| match node.block_node() {
            Some(block) => correct_block(cx, fix, block, rhs.line(), delta),
            None => correct(cx, fix, rhs, delta),
        });
    }
}
