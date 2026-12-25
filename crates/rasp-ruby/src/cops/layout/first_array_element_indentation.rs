use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::multiline_element::{BaseKind, Element, Opening, each_argument_node};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend, Kind::Array],
    autocorrect: true,
    make: |_| Box::new(FirstArrayElementIndentation),
    ..CopDef::new("Layout/FirstArrayElementIndentation")
};

struct FirstArrayElementIndentation;

const ARRAY: Element = Element {
    align_style: "align_brackets",
    place: "an array",
    brace: "bracket",
    full_brace: "square bracket",
};

fn is_incompatible<'a>(cx: &Cx<'a>, array: Node<'a>, opening: Opening<'a>) -> bool {
    cx.is_fixed_indentation("Layout/ArrayAlignment")
        && (!cx.is_style("consistent")
            || (array.child_count() >= 2
                && ARRAY.indent_base(cx, opening, array.node(0)).1 != BaseKind::LineStart))
}

fn check<'a>(cx: &Cx<'a>, array: Node<'a>, opening: Opening<'a>) {
    if is_incompatible(cx, array, opening) || cx.is_ignored_node(array) {
        return;
    }
    let first = array.node(0);
    if let Some(first) = first {
        if first.range().same_line(opening.brace) {
            return;
        }
        ARRAY.check_first(cx, first, opening, 0, first.into());
    }
    if let Some(right) = array.loc_end() {
        ARRAY.check_right(cx, right, opening, first);
    }
}

impl<'a> Cop<'a> for FirstArrayElementIndentation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_call() {
            each_argument_node(cx, node, Kind::Array, |array, opening| {
                check(cx, array, opening);
            });
        } else if let Some(brace) = node.loc_begin() {
            let parenthesis = None;
            check(cx, node, Opening { brace, parenthesis });
        }
    }
}
