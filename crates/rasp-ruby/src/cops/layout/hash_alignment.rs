use std::collections::HashMap;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::hash_alignment_styles::{Deltas, HashLayout, HashStyle, is_checkable};
use crate::kind::Kind;
use crate::rewriter::{Corrector, Ranged};
use crate::util::{signed, spaces};

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Send,
        Kind::Csend,
        Kind::Hash,
        Kind::Super,
        Kind::Yield,
    ],
    autocorrect: true,
    make: |cx| Box::new(HashAlignment::new(cx)),
    ..CopDef::new("Layout/HashAlignment")
};

struct HashAlignment {
    rockets: Option<Vec<HashStyle>>,
    colons: Option<Vec<HashStyle>>,
}

#[derive(Default)]
struct Misalignments<'a> {
    by_style: Vec<(HashStyle, Vec<Node<'a>>)>,
    deltas: HashMap<(HashStyle, Node<'a>), Deltas>,
    unalignable: Vec<HashStyle>,
}

fn styles(cx: &Cx<'_>, key: &str) -> Option<Vec<HashStyle>> {
    let mut styles = Vec::new();
    for name in cx.config.strings(key) {
        let style = match name.as_str() {
            "key" => HashStyle::Key,
            "separator" => HashStyle::Separator,
            "table" => HashStyle::Table,
            _ => return None,
        };
        if !styles.contains(&style) {
            styles.push(style);
        }
    }
    Some(styles)
}

const fn message(style: HashStyle) -> &'static str {
    match style {
        HashStyle::Key => "Align the keys of a hash literal if they span more than one line.",
        HashStyle::Separator => {
            "Align the separators of a hash literal if they span more than one line."
        }
        HashStyle::Table => {
            "Align the keys and values of a hash literal if they span more than one line."
        }
        HashStyle::KeywordSplat => {
            "Align keyword splats with the rest of the hash if it spans more than one line."
        }
    }
}

fn is_ignored_argument(cx: &Cx<'_>, hash: Node<'_>) -> bool {
    match cx.config.str("EnforcedLastArgumentHashStyle") {
        Some("always_ignore") => true,
        Some("ignore_explicit") => hash.is_braces(),
        Some("ignore_implicit") => !hash.is_braces(),
        _ => false,
    }
}

fn is_incompatible(cx: &Cx<'_>, hash: Node<'_>, first: Node<'_>) -> bool {
    let Some(parent) = hash.parent().filter(|parent| parent.is_call()) else {
        return false;
    };
    if !cx.is_fixed_indentation("Layout/ArgumentAlignment") {
        return false;
    }
    let before = match hash.node(0) {
        Some(splat) if splat.is_kwsplat_like() => splat.node(0),
        _ => hash.left_sibling().node(),
    };
    let selector = before.map(Node::range).or_else(|| parent.selector());
    let selector = selector.unwrap_or_else(|| parent.range());
    [selector.line(), selector.last_line()].contains(&first.first_line())
}

fn shift<'a>(fix: &mut Corrector<'a>, delta: i64, at: impl Ranged<'a>) {
    let range = at.as_range();
    let size = usize::try_from(delta.unsigned_abs()).unwrap_or(0);
    if delta > 0 {
        fix.insert_before(range, spaces(size));
    } else if delta < 0 {
        let begin = range.begin_pos();
        fix.remove(range.begin().with_begin(begin.saturating_sub(size)));
    }
}

fn correct_element<'a>(fix: &mut Corrector<'a>, node: Node<'a>, delta: Deltas) {
    if node.is_kwsplat_like() || node.is_value_omission() {
        shift(fix, delta.key, node);
    } else if let (Some(key), Some(value), Some(operator)) =
        (node.key(), node.value(), node.loc_operator())
    {
        shift(fix, delta.key, key);
        shift(fix, delta.separator, operator);
        shift(fix, delta.value, value);
    }
}

impl<'a> Misalignments<'a> {
    fn check(&mut self, style: HashStyle, node: Node<'a>, delta: Deltas) {
        let index = self
            .by_style
            .iter()
            .position(|(other, _)| *other == style)
            .unwrap_or_else(|| {
                self.by_style.push((style, Vec::new()));
                self.by_style.len() - 1
            });
        if delta == Deltas::default() {
            return;
        }
        if delta.key < -signed(node.column()) {
            self.unalignable.push(style);
            return;
        }
        self.deltas.insert((style, node), delta);
        self.by_style[index].1.push(node);
    }

    fn preferred(&self) -> Option<&(HashStyle, Vec<Node<'a>>)> {
        let candidates = || {
            self.by_style
                .iter()
                .filter(|(style, _)| *style != HashStyle::KeywordSplat)
        };
        candidates()
            .filter(|(style, _)| !self.unalignable.contains(style))
            .min_by_key(|(_, nodes)| nodes.len())
            .or_else(|| candidates().min_by_key(|(_, nodes)| nodes.len()))
    }
}

impl HashAlignment {
    fn new(cx: &Cx<'_>) -> Self {
        Self {
            rockets: styles(cx, "EnforcedHashRocketStyle"),
            colons: styles(cx, "EnforcedColonStyle"),
        }
    }

    fn styles_for(&self, node: Node<'_>) -> &[HashStyle] {
        if node.is_kwsplat_like() {
            &[HashStyle::KeywordSplat]
        } else if node.is_hash_rocket() {
            self.rockets.as_deref().unwrap_or_default()
        } else {
            self.colons.as_deref().unwrap_or_default()
        }
    }

    fn check_pairs<'a>(&self, cx: &Cx<'a>, hash: Node<'a>, first: Node<'a>, pairs: &[Node<'a>]) {
        let layout = HashLayout::new(first, pairs);
        let mut found = Misalignments::default();
        for &style in self.styles_for(first) {
            found.check(style, first, layout.first_deltas(style));
        }
        for node in hash.child_nodes() {
            for &style in self.styles_for(node) {
                found.check(style, node, layout.deltas(style, node));
            }
        }
        let splats = found
            .by_style
            .iter()
            .find(|(style, _)| *style == HashStyle::KeywordSplat);
        for (style, nodes) in splats.into_iter().chain(found.preferred()) {
            for &node in nodes {
                cx.add(node, message(*style), |fix| {
                    let delta = self
                        .styles_for(node)
                        .first()
                        .and_then(|&style| found.deltas.get(&(style, node)));
                    if let Some(&delta) = delta {
                        correct_element(fix, node, delta);
                    }
                });
            }
        }
    }
}

impl<'a> Cop<'a> for HashAlignment {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.is(Kind::Hash) {
            if let Some(hash) = node.last_argument().filter(|n| n.is(Kind::Hash))
                && is_ignored_argument(cx, hash)
            {
                cx.ignore_node(hash);
            }
            return;
        }
        let pairs = node.pairs();
        let Some(&first) = pairs.first() else {
            return;
        };
        if node.is_single_line() || cx.is_ignored_node(node) || is_incompatible(cx, node, first) {
            return;
        }
        let (Some(rockets), Some(colons)) = (&self.rockets, &self.colons) else {
            cx.abort();
            return;
        };
        let is_checked =
            |styles: &[HashStyle]| styles.iter().any(|&style| is_checkable(style, node));
        if is_checked(rockets) && is_checked(colons) {
            self.check_pairs(cx, node, first, &pairs);
        }
    }
}
