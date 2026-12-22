use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::hash_shorthand_syntax::{
    HashKeys, check_hash, check_pair, is_keyword_value,
};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Hash, Kind::Pair],
    autocorrect: true,
    incompatible: &[
        "Style/MethodCallWithArgsParentheses",
        "Style/RedundantReturn",
        "Style/SuperWithArgsParentheses",
    ],
    make: |cx| Box::new(HashSyntax(HashKeys::new(cx))),
    ..CopDef::new("Style/HashSyntax")
};

const MSG_19: &str = "Use the new Ruby 1.9 hash syntax.";
const MSG_NO_MIXED_KEYS: &str = "Don't mix styles in the same hash.";
const MSG_HASH_ROCKETS: &str = "Use hash rockets syntax.";

crate::regexes! {
    OLD_KEY = r"^:(.*\S)\s*=>\s*$";
}

struct HashSyntax(HashKeys);

fn is_argument_without_space(hash: Node<'_>) -> bool {
    hash.is_argument()
        && hash
            .parent()
            .and_then(Node::loc_selector)
            .is_some_and(|selector| selector.end_pos() == hash.begin_pos())
}

fn correct_ruby19<'a>(fix: &mut Corrector<'a>, pair: Node<'a>) {
    let (Some(key), Some(operator), Some(hash)) = (pair.key(), pair.loc_operator(), pair.parent())
    else {
        return;
    };
    let range = with_surrounding_space(key.range().join(operator), Space::RIGHT);
    let source = range.source();
    let replacement = OLD_KEY.captures(source).map_or_else(
        || source.to_owned(),
        |found| {
            let (whole, name) = (found.get(0).map_or(0..0, |m| m.range()), &found[1]);
            let space = if is_argument_without_space(hash) {
                " "
            } else {
                ""
            };
            format!(
                "{}{space}{name}: {}",
                &source[..whole.start],
                &source[whole.end..]
            )
        },
    );
    fix.replace(range, replacement);
    if hash.parent().is_some_and(|parent| parent.is(Kind::Return))
        && !hash.is_braces()
        && hash.pairs().first().is_some_and(|first| first.same(pair))
    {
        fix.wrap(hash, "{", "}");
    }
}

fn correct_hash_rockets<'a>(fix: &mut Corrector<'a>, pair: Node<'a>) {
    let (Some(key), Some(operator)) = (pair.key(), pair.loc_operator()) else {
        return;
    };
    let is_omitted = pair.is_value_omission();
    let delimiter = if pair.is_hash_rocket() { ": " } else { " => " };
    let value = if is_omitted { key.source() } else { "" };
    fix.replace(key, format!(":{}{delimiter}{value}", key.source()));
    let space = if is_omitted {
        Space::BOTH.no_newlines()
    } else {
        Space::BOTH
    };
    fix.remove(with_surrounding_space(operator, space));
}

impl HashSyntax {
    fn check_delimiter<'a>(&self, cx: &Cx<'a>, pairs: &[Node<'a>], delimiter: &str, message: &str) {
        for &pair in pairs.iter().filter(|pair| pair.delimiter() == delimiter) {
            if pair.is_value_omission() && is_keyword_value(pair) {
                continue;
            }
            let Some(operator) = pair.loc_operator() else {
                continue;
            };
            cx.add(pair.range().begin().join(operator), message, |fix| {
                self.correct(cx, fix, pairs, pair);
            });
        }
    }

    fn correct<'a>(
        &self,
        cx: &Cx<'a>,
        fix: &mut Corrector<'a>,
        pairs: &[Node<'a>],
        pair: Node<'a>,
    ) {
        let is_no_mixed = matches!(cx.style(), "ruby19_no_mixed_keys" | "no_mixed_keys");
        if cx.is_style("hash_rockets")
            || self.0.is_rockets_forced(pairs)
            || (is_no_mixed && pair.is_colon())
        {
            correct_hash_rockets(fix, pair);
        } else {
            correct_ruby19(fix, pair);
        }
    }
}

impl<'a> Cop<'a> for HashSyntax {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Pair) {
            check_pair(cx, &self.0, node);
            return;
        }
        let pairs = node.pairs();
        let Some(first) = pairs.first() else {
            return;
        };
        check_hash(cx, &self.0, node);
        let is_forced = self.0.is_rockets_forced(&pairs);
        let is_symbols = || self.0.is_symbols(&pairs);
        let (delimiter, message) = match cx.style() {
            _ if is_forced => (":", MSG_HASH_ROCKETS),
            "hash_rockets" => (":", MSG_HASH_ROCKETS),
            "ruby19_no_mixed_keys" if is_symbols() => ("=>", MSG_19),
            "no_mixed_keys" if is_symbols() && !first.is_hash_rocket() => ("=>", MSG_NO_MIXED_KEYS),
            "ruby19_no_mixed_keys" | "no_mixed_keys" => (":", MSG_NO_MIXED_KEYS),
            _ if is_symbols() => ("=>", MSG_19),
            _ => return,
        };
        self.check_delimiter(cx, &pairs, delimiter, message);
    }
}
