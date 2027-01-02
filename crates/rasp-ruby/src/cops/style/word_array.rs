use rustc_hash::FxHashMap;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::percent_array::{
    check_bracketed_array, check_percent_array, interpolated_string_literal, is_bracketed_array_of,
};
use crate::kind::Kind;
use crate::ruby_regex::Regexp;
use crate::util::str_literal;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Array],
    autocorrect: true,
    make: |cx| {
        Box::new(WordArray {
            word: Regexp::compile(&cx.config.strings("WordRegex").concat(), "").ok(),
            matrices: FxHashMap::default(),
        })
    },
    ..CopDef::new("Style/WordArray")
};

struct WordArray {
    word: Option<Regexp>,
    matrices: FxHashMap<u32, bool>,
}

fn is_complex(word: Option<&Regexp>, node: Node<'_>) -> bool {
    node.child_nodes()
        .filter(|value| value.is(Kind::Str))
        .any(|value| {
            value.str_value().is_none_or(|text| {
                text.contains(' ') || word.is_some_and(|word| !word.is_match(text))
            })
        })
}

fn is_complex_matrix(word: &Regexp, array: Node<'_>) -> bool {
    array.child_nodes().all(|value| value.is(Kind::Array))
        && array
            .child_nodes()
            .any(|value| is_complex(Some(word), value))
}

fn literal(word: Node<'_>) -> String {
    if word.is(Kind::Dstr) {
        interpolated_string_literal(word)
    } else {
        str_literal(word)
    }
}

impl<'a> Cop<'a> for WordArray {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if is_bracketed_array_of(Kind::Str, node) {
            let Some(word) = &self.word else {
                cx.abort();
                return;
            };
            if node.child_nodes().any(Node::is_heredoc) || is_complex(Some(word), node) {
                return;
            }
            let matrix = node.parent().filter(|parent| parent.is(Kind::Array));
            let is_in_complex_matrix = matrix.is_some_and(|parent| {
                *self
                    .matrices
                    .entry(parent.id())
                    .or_insert_with(|| is_complex_matrix(word, parent))
            });
            if !is_in_complex_matrix {
                let message = "Use `%w` or `%W` for an array of words.";
                check_bracketed_array(cx, node, 'w', message);
            }
        } else if node.is_percent_literal_of("wW") {
            check_percent_array(cx, node, is_complex(None, node), "words", literal);
        }
    }
}
