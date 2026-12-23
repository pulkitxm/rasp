use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::has_heredoc;
use crate::cops::rspec::metadata::metadata_of;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(SortMetadata),
    ..CopDef::new("RSpec/SortMetadata")
};

struct SortMetadata;

fn trailing_symbols<'a>(call: Node<'a>, mut arguments: Vec<Node<'a>>) -> Vec<Node<'a>> {
    let is_known = |last: Node<'_>| last.is_any(&[Kind::Hash, Kind::Sym]) || last.is_any_str();
    if call.last_argument().is_some_and(|last| !is_known(last)) {
        _ = arguments.pop();
    }
    let others = arguments
        .iter()
        .rposition(|argument| !argument.is(Kind::Sym));
    arguments.split_off(others.map_or(0, |last| last + 1))
}

fn symbol_order(symbol: Node<'_>) -> String {
    symbol.sym(0).unwrap_or_default().to_lowercase()
}

fn pair_order(pair: Node<'_>) -> String {
    pair.key().map_or("", Node::source).to_lowercase()
}

fn is_replaceable(symbols: &[Node<'_>], hash: Option<Node<'_>>) -> bool {
    hash.is_none_or(|hash| {
        hash.child_nodes().all(|child| child.is(Kind::Pair))
            && (symbols.is_empty() || hash.child_count() == 0 || !hash.is_braces())
    })
}

fn has_one_call(hash: Node<'_>) -> bool {
    let calls = hash.pairs().into_iter().filter(|pair| {
        let mut values = pair.each_node();
        values.any(|value| value.is_any(&[Kind::Send, Kind::Csend, Kind::Yield]))
    });
    calls.count() < 2
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    for metadata in metadata_of(cx, node) {
        let is_equivalent = !cx.keeps_code()
            || (metadata.names_are_unique() && metadata.hash.is_none_or(has_one_call));
        let symbols = trailing_symbols(metadata.owner, metadata.symbols);
        let pairs = metadata.hash.map(Node::pairs).unwrap_or_default();
        if symbols.is_sorted_by_key(|symbol| symbol_order(*symbol))
            && pairs.is_sorted_by_key(|pair| pair_order(*pair))
        {
            continue;
        }
        let all = [symbols.clone(), pairs.clone()].concat();
        let (Some(first), Some(last)) = (all.first(), all.last()) else {
            continue;
        };
        let range = first.range().with_end(last.end_pos());
        cx.add(range, "Sort metadata alphabetically.", |fix| {
            if !is_equivalent
                || !is_replaceable(&symbols, metadata.hash)
                || all.iter().any(|item| has_heredoc(*item))
            {
                return;
            }
            let (mut symbols, mut pairs) = (symbols, pairs);
            symbols.sort_by_cached_key(|symbol| symbol_order(*symbol));
            pairs.sort_by_cached_key(|pair| pair_order(*pair));
            let sorted: Vec<_> = symbols.into_iter().chain(pairs).map(Node::source).collect();
            fix.replace(range, sorted.join(", "));
        });
    }
}

impl<'a> Cop<'a> for SortMetadata {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
