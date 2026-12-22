use crate::alignment::{leading_whitespace, line_prefix};
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::end_alignment::start_line_range;
use crate::kind::Kind;
use crate::source::{Range, RubyStr};
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Resbody, Kind::Ensure],
    autocorrect: true,
    make: |_| Box::new(RescueEnsureAlignment),
    ..CopDef::new("Layout/RescueEnsureAlignment")
};

struct RescueEnsureAlignment;

fn is_owner(node: Node<'_>) -> bool {
    node.is_any_def()
        || node.is_any_block()
        || node.is_any(&[Kind::Kwbegin, Kind::Class, Kind::Module, Kind::Sclass])
}

fn is_aligned_with_method(block: Node<'_>, keyword: Range<'_>) -> bool {
    let (Some(begin), Some(send)) = (block.loc_begin(), block.send_node()) else {
        return false;
    };
    let selector = match send.kind() {
        Kind::Send | Kind::Csend => send.loc_selector(),
        _ => send.expr(),
    };
    [send.loc_dot(), selector]
        .into_iter()
        .flatten()
        .any(|range| range.same_line(begin) && range.column() == keyword.column())
}

fn alignment_node<'a>(node: Node<'a>, keyword: Range<'a>) -> Option<Node<'a>> {
    let owner = node.ancestors().find(|ancestor| is_owner(*ancestor))?;
    if owner.is(Kind::Kwbegin) {
        return Some(owner);
    }
    if is_aligned_with_method(owner, keyword) {
        return None;
    }
    let outer = owner.parent().filter(|parent| {
        let is_assigned = parent.is_assignment() && parent.first_line() == owner.first_line();
        let is_modifier = owner.is_any_def()
            && (parent.is_access_modifier()
                || parent.is_method_in(&["public_class_method", "private_class_method"]));
        is_assigned || is_modifier
    });
    outer.or(Some(owner))
}

fn alignment_location<'a>(cx: &Cx<'a>, node: Node<'a>) -> Range<'a> {
    let config = cx.all.for_cop("Layout/BeginEndAlignment");
    if config.truthy("Enabled") && config.str("EnforcedStyleAlignWith") == Some("start_of_line") {
        return start_line_range(node);
    }
    match node.send_node() {
        Some(send) => {
            let line = cx.src.line_range(send.last_line());
            line.with_begin(line.begin_pos() + line.source().indentation())
        }
        None => node.range(),
    }
}

fn beginning_end(node: Node<'_>) -> Option<Range<'_>> {
    match node.kind() {
        Kind::Block | Kind::Numblock | Kind::Itblock | Kind::Kwbegin => node.loc_begin(),
        Kind::Def
        | Kind::Defs
        | Kind::Class
        | Kind::Module
        | Kind::Lvasgn
        | Kind::Ivasgn
        | Kind::Cvasgn
        | Kind::Gvasgn
        | Kind::Casgn => node.loc_name(),
        Kind::Sclass | Kind::Masgn | Kind::OpAsgn | Kind::OrAsgn | Kind::AndAsgn => {
            node.node(0).map(Node::range)
        }
        _ => node
            .receiver()
            .map(Node::range)
            .or_else(|| node.child_nodes().next()?.loc_name()),
    }
}

impl<'a> Cop<'a> for RescueEnsureAlignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(keyword) = node.loc_keyword() else {
            return;
        };
        let is_modifier = cx
            .first_token_of(keyword)
            .is_some_and(|token| token.is_rescue_modifier());
        if is_modifier && node.is(Kind::Resbody) {
            return;
        }
        let Some(aligned) = alignment_node(node, keyword) else {
            return;
        };
        let location = alignment_location(cx, aligned);
        if location.column() == keyword.column() || location.same_line(keyword) {
            return;
        }
        let Some(ending) = beginning_end(aligned) else {
            return;
        };
        let message = format!(
            "`{}` at {}, {} is not aligned with `{}` at {}, {}.",
            keyword.source(),
            keyword.line(),
            keyword.column(),
            location.with_end(ending.end_pos()).source(),
            location.line(),
            location.column()
        );
        cx.add(keyword, message, |fix| {
            let whitespace = line_prefix(keyword);
            if !whitespace.source().strip_ws().is_empty() {
                return;
            }
            if !cx.is_using_tabs() {
                fix.replace(whitespace, spaces(location.column()));
            } else if location.begins_its_line() {
                fix.replace(whitespace, leading_whitespace(location.source_line()));
            }
        });
    }
}
