/*! Ported from `compiler/rustc_ast/src/util/literal.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use rustc_literal_escaper::unescape_str;

use crate::syntax::ast::token::{Lit, LitKind};
use crate::syntax::span::{Symbol, sym};

const FLOAT_SUFFIXES: [Symbol; 4] = [sym::f16, sym::f32, sym::f64, sym::f128];

const INTEGER_SUFFIXES: [Symbol; 12] = [
    sym::isize,
    sym::i8,
    sym::i16,
    sym::i32,
    sym::i64,
    sym::i128,
    sym::usize,
    sym::u8,
    sym::u16,
    sym::u32,
    sym::u64,
    sym::u128,
];

impl Lit {
    pub(crate) fn unescaped_str(self) -> Option<Symbol> {
        match self.kind {
            LitKind::StrRaw(_) => Some(self.symbol),
            LitKind::Str => {
                let text = self.symbol.as_str();
                if !text.contains('\\') {
                    return Some(self.symbol);
                }
                let mut unescaped = String::with_capacity(text.len());
                unescape_str(&text, |_, char| {
                    if let Ok(char) = char {
                        unescaped.push(char);
                    }
                });
                Some(Symbol::intern(&unescaped))
            }
            _ => None,
        }
    }
}

fn is_float_suffix(suffix: Option<Symbol>) -> bool {
    suffix.is_none_or(|suffix| FLOAT_SUFFIXES.contains(&suffix))
}

fn is_valid_integer(lit: Lit) -> bool {
    let digits: String = lit
        .symbol
        .as_str()
        .chars()
        .filter(|char| *char != '_')
        .collect();
    let (radix, value) = match digits.as_bytes() {
        [b'0', b'x', ..] => (16, digits.get(2..)),
        [b'0', b'o', ..] => (8, digits.get(2..)),
        [b'0', b'b', ..] => (2, digits.get(2..)),
        _ => (10, digits.get(..)),
    };
    match lit.suffix {
        Some(suffix) if !INTEGER_SUFFIXES.contains(&suffix) => {
            radix == 10 && FLOAT_SUFFIXES.contains(&suffix)
        }
        _ => value.is_some_and(|value| u128::from_str_radix(value, radix).is_ok()),
    }
}

pub(crate) fn is_valid_literal(lit: Lit) -> bool {
    match lit.kind {
        LitKind::Integer => is_valid_integer(lit),
        LitKind::Float => is_float_suffix(lit.suffix),
        _ => lit.suffix.is_none(),
    }
}
