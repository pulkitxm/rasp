use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Hash],
    autocorrect: true,
    incompatible: &["Style/TrailingCommaInHashLiteral"],
    make: |_| Box::new(RedundantDoubleSplatHashBraces),
    ..CopDef::new("Style/RedundantDoubleSplatHashBraces")
};

struct RedundantDoubleSplatHashBraces;

fn is_mergeable(node: Node<'_>) -> bool {
    !node.is_call()
        || (node.is_method_in(&["merge", "merge!"]) && node.parent().is_none_or(is_mergeable))
}

fn is_allowed_receiver(kwsplat: Node<'_>) -> bool {
    let Some(first) = kwsplat.node(0) else {
        return false;
    };
    if !first.is_call() {
        return first.is_any_block();
    }
    let root = std::iter::successors(first.receiver(), |node| node.receiver()).last();
    root.is_none_or(|root| !root.is(Kind::Hash))
}

fn argument_source(argument: Node<'_>) -> String {
    if !argument.is(Kind::Hash) {
        return format!("**{}", argument.source());
    }
    if !argument.is_braces() {
        return argument.source().to_owned();
    }
    let pairs: Vec<_> = argument.pairs().into_iter().map(Node::source).collect();
    pairs.join(", ")
}

fn correct<'a>(fix: &mut Corrector<'a>, hash: Node<'a>, kwsplat: Node<'a>) -> Option<()> {
    let (first, last) = (hash.node(0)?.range(), hash.last_child().node()?.range());
    fix.remove(kwsplat.loc_operator()?);
    fix.remove(hash.loc_begin()?.join(first.begin()));
    fix.remove(last.end().join(hash.loc_end()?));
    let merges: Vec<_> = kwsplat
        .descendants_of(&[Kind::Send, Kind::Csend])
        .filter(|&node| is_mergeable(node))
        .collect();
    let (Some(outer), Some(inner)) = (merges.first(), merges.last()) else {
        return Some(());
    };
    let arguments: String = merges
        .iter()
        .rev()
        .map(|merge| {
            let sources: Vec<_> = merge.arguments().into_iter().map(argument_source).collect();
            format!(", {}", sources.join(", "))
        })
        .collect();
    fix.replace(inner.loc_dot()?.with_end(outer.end_pos()), arguments);
    Some(())
}

impl<'a> Cop<'a> for RedundantDoubleSplatHashBraces {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let pairs = node.pairs();
        let is_merged = node.parent().is_some_and(|parent| {
            (parent.is_call() || parent.is(Kind::Kwsplat)) && is_mergeable(parent)
        });
        if pairs.is_empty()
            || !is_merged
            || !node.is_braces()
            || pairs.iter().any(|pair| pair.is_hash_rocket())
        {
            return;
        }
        let Some(kwsplat) = node
            .ancestor_of(&[Kind::Kwsplat])
            .filter(|&kwsplat| !is_allowed_receiver(kwsplat))
        else {
            return;
        };
        let message =
            "Remove the redundant double splat and braces, use keyword arguments directly.";
        cx.add(kwsplat, message, |fix| {
            if correct(fix, node, kwsplat).is_none() {
                cx.abort();
            }
        });
    }
}
