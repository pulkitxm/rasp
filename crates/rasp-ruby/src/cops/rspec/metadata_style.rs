use crate::ast::Node;
use crate::config::inspect_sym;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::metadata::{Metadata, metadata_of, removable_range};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::util::{Side, Space, with_surrounding_comma, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    make: |_| Box::new(MetadataStyle),
    ..CopDef::new("RSpec/MetadataStyle")
};

struct MetadataStyle;

fn is_plain_name(name: &str) -> bool {
    let stem = name.strip_suffix(['?', '!']).unwrap_or(name);
    !stem.is_empty()
        && !stem.starts_with(|c: char| c.is_ascii_digit())
        && stem.chars().all(|c| c.is_alphanumeric() || c == '_')
}

fn is_true_flag(pair: Node<'_>) -> bool {
    pair.key().is_some_and(|key| key.is(Kind::Sym))
        && pair.value().is_some_and(|value| value.is(Kind::True))
}

fn range_to_remove(pair: Node<'_>) -> Option<Range<'_>> {
    let hash = pair.parent()?;
    if !hash.is_braces() || pair.sibling_index() != Some(0) {
        return removable_range(pair);
    }
    if hash.child_count() == 1 {
        return Some(pair.range());
    }
    let with_comma = with_surrounding_comma(pair, Side::Right);
    (with_comma.end_pos() > pair.end_pos())
        .then(|| with_surrounding_space(with_comma, Space::RIGHT))
}

fn use_symbol<'a>(fix: &mut Corrector<'a>, pair: Node<'a>) -> Option<()> {
    let range = range_to_remove(pair)?;
    let previous = pair.parent()?.left_sibling().node()?;
    let name = pair.key()?.sym(0)?;
    fix.remove(range);
    fix.insert_after(previous, format!(", {}", inspect_sym(name)));
    Some(())
}

fn use_pair<'a>(fix: &mut Corrector<'a>, call: Node<'a>, symbol: Node<'a>) -> Option<()> {
    let last = call.last_argument()?;
    if !last.is_any(&[Kind::Hash, Kind::Sym]) {
        return None;
    }
    let range = removable_range(symbol)?;
    let pair = symbol
        .sym(0)
        .filter(|name| is_plain_name(name))
        .map(|name| format!("{name}: true"))?;
    if last.is(Kind::Sym) {
        let end = call.loc_end().unwrap_or_else(|| call.range().end());
        let rest = last.range().end().with_end(end.begin_pos());
        if rest.source().contains([',', '\n']) {
            return last.same(symbol).then(|| fix.replace(symbol, pair));
        }
        fix.insert_before(end, format!(", {pair}"));
    } else if let Some(element) = last.last_child().node() {
        fix.insert_after(element, format!(", {pair}"));
    } else {
        fix.insert_after(last.loc_begin()?, format!(" {pair} "));
    }
    fix.remove(range);
    Some(())
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let style = cx.style();
    let message = format!("Use {style} style for metadata.");
    for metadata in metadata_of(cx, node) {
        let is_equivalent = !cx.keeps_code() || metadata.names_are_unique();
        let Metadata {
            owner,
            symbols,
            hash,
        } = metadata;
        if style == "hash" {
            for symbol in symbols
                .into_iter()
                .filter(|argument| argument.is(Kind::Sym))
            {
                cx.add(symbol, message.clone(), |fix| {
                    if is_equivalent {
                        use_pair(fix, owner, symbol);
                    }
                });
            }
        } else {
            let flags = hash.map(Node::pairs).unwrap_or_default();
            for pair in flags.into_iter().filter(|pair| is_true_flag(*pair)) {
                cx.add(pair, message.clone(), |fix| {
                    if is_equivalent {
                        use_symbol(fix, pair);
                    }
                });
            }
        }
    }
}

impl<'a> Cop<'a> for MetadataStyle {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
