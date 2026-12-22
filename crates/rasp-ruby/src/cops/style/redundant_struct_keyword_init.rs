use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["new"],
    min_ruby: 32,
    autocorrect: true,
    make: |_| Box::new(RedundantStructKeywordInit),
    ..CopDef::new("Style/RedundantStructKeywordInit")
};

struct RedundantStructKeywordInit;

fn is_keyword_init(pair: Node<'_>) -> bool {
    let is_name = |key: Node<'_>| key.is(Kind::Sym) && key.sym(0) == Some("keyword_init");
    pair.key().is_some_and(is_name)
        && pair
            .value()
            .is_some_and(|value| value.is_any(&[Kind::True, Kind::False, Kind::Nil]))
}

fn range_within_hash<'a>(pair: Node<'a>) -> Range<'a> {
    if let Some(left) = pair.left_sibling().node() {
        left.range().end().join(pair.range())
    } else if let Some(right) = pair.right_sibling().node() {
        pair.range().begin().join(right.range().begin())
    } else {
        pair.range()
    }
}

fn range_emptying_hash<'a>(hash: Node<'a>, pair: Node<'a>) -> Range<'a> {
    hash.left_sibling().node().map_or_else(
        || pair.range(),
        |preceding| preceding.range().end().join(pair.range().end()),
    )
}

impl<'a> Cop<'a> for RedundantStructKeywordInit {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_struct = node.receiver().is_some_and(|n| n.is_global_const("Struct"));
        let Some(hash) = node
            .last_argument()
            .filter(|last| is_struct && last.is(Kind::Hash))
        else {
            return;
        };
        let pairs = hash.pairs();
        let inits: Vec<_> = pairs
            .iter()
            .copied()
            .filter(|pair| is_keyword_init(*pair))
            .collect();
        let is_false = |pair: &Node<'_>| pair.value().is_some_and(|value| value.is(Kind::False));
        if inits.iter().any(is_false) {
            return;
        }
        let is_emptying = inits.len() == pairs.len();
        let is_leaving_brace = hash.is_braces() && hash.left_sibling().node().is_some();
        for &pair in &inits {
            let value = pair.value().map_or("", Node::source);
            let message = format!("Remove the redundant `keyword_init: {value}`.");
            cx.add(pair, message, |fix| {
                let has_double_splat_before = pair
                    .left_siblings()
                    .iter()
                    .any(|left| left.node().is_some_and(|left| !left.is(Kind::Pair)));
                if !is_emptying {
                    fix.remove(range_within_hash(pair));
                } else if !is_leaving_brace && !has_double_splat_before {
                    fix.remove(range_emptying_hash(hash, pair));
                }
            });
        }
    }
}
