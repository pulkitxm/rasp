use crate::alignment::Target;
use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::hash_alignment_styles::{HashStyle, is_checkable};
use crate::cops::shared::multiline_element::{Element, Opening, each_argument_node};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend, Kind::Hash],
    autocorrect: true,
    make: |_| Box::new(FirstHashElementIndentation),
    ..CopDef::new("Layout/FirstHashElementIndentation")
};

struct FirstHashElementIndentation;

const HASH: Element = Element {
    align_style: "align_braces",
    place: "a hash",
    brace: "brace",
    full_brace: "curly brace",
};

fn is_separator_aligned<'a>(cx: &Cx<'a>, hash: Node<'a>, first: Node<'a>) -> bool {
    let key = if first.loc_is(LocKey::Operator, ":") {
        "EnforcedColonStyle"
    } else {
        "EnforcedHashRocketStyle"
    };
    cx.all.for_cop("Layout/HashAlignment").str(key) == Some("separator")
        && is_checkable(HashStyle::Separator, hash)
}

fn longest_key_offset(pairs: &[Node<'_>], first: Node<'_>) -> usize {
    let Some(first) = first.key().filter(|key| key.is_single_line()) else {
        return 0;
    };
    let longest = pairs
        .iter()
        .filter_map(|pair| pair.key())
        .filter(|key| key.is_single_line())
        .map(|key| key.range().size())
        .max();
    longest.map_or(0, |longest| longest - first.range().size())
}

fn target<'a>(cx: &Cx<'a>, pair: Node<'a>) -> Target<'a> {
    let is_value_below = pair.value().map(Node::first_line) > pair.key().map(Node::first_line);
    if is_value_below {
        cx.src.line_range(pair.first_line()).into()
    } else {
        pair.into()
    }
}

fn check<'a>(cx: &Cx<'a>, hash: Node<'a>, opening: Opening<'a>) {
    if cx.is_ignored_node(hash) {
        return;
    }
    let pairs = hash.pairs();
    let first = pairs.first().copied();
    if let Some(first) = first {
        if first.range().same_line(opening.brace) {
            return;
        }
        if first.range().begins_its_line() {
            let offset = if is_separator_aligned(cx, hash, first) {
                longest_key_offset(&pairs, first)
            } else {
                0
            };
            HASH.check_first(cx, first, opening, offset, target(cx, first));
        }
    }
    if let Some(right) = hash.loc_end() {
        HASH.check_right(cx, right, opening, first);
    }
}

impl<'a> Cop<'a> for FirstHashElementIndentation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Hash) {
            if let Some(brace) = node.loc_begin() {
                let parenthesis = None;
                check(cx, node, Opening { brace, parenthesis });
            }
        } else if !cx.is_fixed_indentation("Layout/ArgumentAlignment") {
            each_argument_node(cx, node, Kind::Hash, |hash, opening| {
                check(cx, hash, opening);
            });
        }
    }
}
