use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::directive::Directive;
use crate::file::Comment;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr, is_space};
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Send,
        Kind::Csend,
        Kind::Super,
        Kind::Yield,
        Kind::Block,
    ],
    autocorrect: true,
    incompatible: &[
        "Style/MethodCallWithArgsParentheses",
        "Style/RedundantBegin",
        "Style/RescueStandardError",
    ],
    make: |cx| {
        Box::new(BlockDelimiters {
            allowed: AllowedPatterns::new(cx),
            braces_required: cx.config.strings("BracesRequiredMethods"),
            functional: cx.config.strings("FunctionalMethods"),
            procedural: cx.config.strings("ProceduralMethods"),
        })
    },
    ..CopDef::new("Style/BlockDelimiters")
};

struct BlockDelimiters {
    allowed: AllowedPatterns,
    braces_required: Vec<String>,
    functional: Vec<String>,
    procedural: Vec<String>,
}

fn has_name(names: &[String], name: &str) -> bool {
    names.iter().any(|other| other == name)
}

fn ignore_argument_blocks<'a>(cx: &Cx<'a>, node: Node<'a>) {
    match node.kind() {
        Kind::Block | Kind::Numblock | Kind::Itblock => cx.ignore_node(node),
        Kind::Send | Kind::Csend => {
            for child in node.child_nodes() {
                ignore_argument_blocks(cx, child);
            }
        }
        Kind::Hash if node.is_braces() => {}
        Kind::Hash | Kind::Pair => {
            for child in node.child_nodes() {
                ignore_argument_blocks(cx, child);
            }
        }
        _ => {}
    }
}

fn check_call<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let arguments = node.arguments();
    let is_operator_with_block =
        node.is_operator_method() && arguments.len() == 1 && arguments[0].is(Kind::Block);
    if node.is_parenthesized() || node.is_assignment_method() || is_operator_with_block {
        return;
    }
    for argument in arguments {
        ignore_argument_blocks(cx, argument);
    }
}

fn is_modifier_rescue(rescue: Node<'_>) -> bool {
    let follows_directly = |body: Node<'_>| {
        let handler = rescue.node(1).map_or(rescue.end_pos(), Node::begin_pos);
        let between = body.range().end().with_end(handler);
        !between.source().contains([';', '\n'])
    };
    rescue.body().is_some_and(follows_directly)
        && rescue.else_branch().is_none()
        && matches!(
            rescue.resbody_branches().as_slice(),
            [resbody] if resbody.exceptions().is_empty() && resbody.child(1).is_none()
        )
}

pub(crate) fn requires_do_end(node: Node<'_>) -> bool {
    !node.is_braces()
        && !node.is_multiline()
        && node.body().is_some_and(|body| {
            body.is(Kind::Ensure) || (body.is(Kind::Rescue) && !is_modifier_rescue(body))
        })
}

fn is_collection_of_for_loop(node: Node<'_>) -> bool {
    node.parent()
        .is_some_and(|parent| parent.is(Kind::For) && parent.node(1) == Some(node))
}

fn is_return_value_used(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        if parent.is(Kind::Begin) {
            is_return_value_used(parent)
        } else {
            parent.is_assignment() || parent.is_call()
        }
    })
}

fn is_return_value_of_scope(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        parent.kind().is_conditional()
            || parent.kind().is_operator_keyword()
            || parent.is_any(&[Kind::Array, Kind::Irange, Kind::Erange])
            || parent.last_child().node() == Some(node)
    })
}

fn is_loop_condition(node: Node<'_>) -> bool {
    std::iter::successors(Some(node), |node| {
        node.parent().filter(|parent| !parent.is_any_block())
    })
    .any(|node| {
        node.parent().is_some_and(|parent| {
            parent.is_any(&[Kind::While, Kind::Until])
                && parent.condition().is_some_and(|c| c.same(node))
        })
    })
}

pub(crate) fn would_break_code(node: Node<'_>) -> bool {
    if node.is_braces() {
        return is_loop_condition(node);
    }
    node.send_node()
        .is_some_and(|send| send.has_arguments() && !send.is_parenthesized())
}

fn end_of_chain(node: Node<'_>) -> Node<'_> {
    if let Some(block) = node.block_node() {
        return end_of_chain(block);
    }
    match node.parent() {
        Some(parent) if node.is_chained() => end_of_chain(parent),
        _ => node,
    }
}

fn move_comment_before_block<'a>(
    fix: &mut Corrector<'a>,
    comment: Comment<'a>,
    node: Node<'a>,
    closing: Range<'a>,
) {
    if Directive::new(comment).mode.is_some() {
        return;
    }
    let last = match node.parent() {
        Some(parent) if node.is_chained() => end_of_chain(parent).range(),
        _ => closing,
    };
    let before = last.end().join(comment.range.begin());
    let kept = before.source().trim_end_matches(is_space).char_len();
    let before = before.resize(kept);
    fix.remove(with_surrounding_space(comment.range, Space::RIGHT));
    let trailing = before.end().join(comment.range.begin());
    if !trailing.is_empty() && trailing.source().is_blank() {
        fix.remove(trailing);
    }
    fix.insert_after(before, "\n");
    fix.insert_before(node, format!("{}\n", comment.text()));
}

fn replace_braces<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    let (Some(begin), Some(end)) = (node.loc_begin(), node.loc_end()) else {
        return;
    };
    let is_space_at = |found: Option<char>| found.is_some_and(is_space);
    for range in [begin, end] {
        if !is_space_at(cx.src.char_before(range.begin_pos())) {
            fix.insert_before(range, " ");
        }
    }
    if !is_space_at(cx.src.char(begin.end_pos())) {
        fix.insert_after(begin, " ");
    }
    fix.replace(begin, "do");
    if let Some(comment) = cx.comment_at_line(end.line()) {
        move_comment_before_block(fix, comment, node, end);
    }
    fix.replace(end, "end");
}

pub(crate) fn replace_do_end<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    let (Some(begin), Some(end)) = (node.loc_begin(), node.loc_end()) else {
        return;
    };
    if !cx.src.char(begin.end_pos()).is_some_and(is_space) {
        fix.insert_after(begin, " ");
    }
    fix.replace(begin, "{");
    fix.replace(end, "}");
    let has_rescue = node
        .child_nodes()
        .any(|child| child.is_any(&[Kind::Rescue, Kind::Ensure]));
    if let Some(body) = node.body().filter(|_| has_rescue && node.is_multiline()) {
        let last = body
            .each_node()
            .filter(|n| n.is_any_str())
            .filter_map(|n| n.loc(LocKey::HeredocEnd))
            .fold(body.range(), |last, end| {
                if end.end_pos() > last.end_pos() {
                    end
                } else {
                    last
                }
            });
        fix.insert_before(body, "begin\n");
        fix.insert_after(last, "\nend");
    }
}

impl BlockDelimiters {
    fn is_proper<'a>(&self, cx: &Cx<'a>, node: Node<'a>) -> bool {
        let name = node.method_name();
        if requires_do_end(node)
            || is_collection_of_for_loop(node)
            || is_allowed_method(cx.config, name)
            || self.allowed.matches(cx, name)
        {
            return true;
        }
        let is_braces = node.is_braces();
        if has_name(&self.braces_required, name) {
            return is_braces;
        }
        match cx.style() {
            "line_count_based" => node.is_multiline() != is_braces,
            "semantic" => self.is_semantic(cx, node),
            "braces_for_chaining" => is_braces == (!node.is_multiline() || node.is_chained()),
            _ => is_braces,
        }
    }

    fn is_semantic<'a>(&self, cx: &Cx<'a>, node: Node<'a>) -> bool {
        let name = node.method_name();
        if !node.is_braces() {
            return has_name(&self.procedural, name) || !is_return_value_used(node);
        }
        has_name(&self.functional, name)
            || is_return_value_used(node)
            || is_return_value_of_scope(node)
            || (cx.config.truthy("AllowBracesOnProceduralOneLiners") && node.is_single_line())
    }

    fn message<'a>(&self, cx: &Cx<'a>, node: Node<'a>) -> String {
        let name = node.method_name();
        if has_name(&self.braces_required, name) {
            return format!("Brace delimiters `{{...}}` required for '{name}' method.");
        }
        match cx.style() {
            "line_count_based" if node.is_multiline() => {
                "Avoid using `{...}` for multi-line blocks."
            }
            "semantic" if node.is_braces() => {
                "Prefer `do...end` over `{...}` for procedural blocks."
            }
            "semantic" => "Prefer `{...}` over `do...end` for functional blocks.",
            "braces_for_chaining" if node.is_multiline() && node.is_chained() => {
                "Prefer `{...}` over `do...end` for multi-line chained blocks."
            }
            "braces_for_chaining" if node.is_multiline() => {
                "Prefer `do...end` for multi-line blocks without chaining."
            }
            "always_braces" => "Prefer `{...}` over `do...end` for blocks.",
            _ => "Prefer `{...}` over `do...end` for single-line blocks.",
        }
        .to_owned()
    }
}

impl<'a> Cop<'a> for BlockDelimiters {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.is_any_block() {
            check_call(cx, node);
            return;
        }
        if cx.is_part_of_ignored_node(node) || self.is_proper(cx, node) {
            return;
        }
        let Some(begin) = node.loc_begin() else {
            return;
        };
        cx.add(begin, self.message(cx, node), |fix| {
            if !would_break_code(node) {
                if node.is_braces() {
                    replace_braces(cx, fix, node);
                } else {
                    replace_do_end(cx, fix, node);
                }
            }
            cx.ignore_node(node);
        });
    }
}
