/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use crate::edit::Replacement;
use crate::input::{Input, Token};

const ORDER: [&str; 14] = [
    "public",
    "protected",
    "private",
    "abstract",
    "default",
    "static",
    "sealed",
    "non-sealed",
    "final",
    "transient",
    "volatile",
    "synchronized",
    "native",
    "strictfp",
];

struct Modifier<'i> {
    rank: usize,
    first: &'i Token,
    last: &'i Token,
}

fn rank(text: &str) -> Option<usize> {
    ORDER.iter().position(|modifier| *modifier == text)
}

fn next<'i>(input: &'i Input<'_>, at: &mut usize) -> Option<Modifier<'i>> {
    let first = &input.tokens[*at];
    *at += 1;
    if first.tok.text(input.source) != "non" {
        return Some(Modifier {
            rank: rank(first.tok.text(input.source))?,
            first,
            last: first,
        });
    }
    let dash = input.tokens.get(*at)?;
    *at += 1;
    if dash.tok.text(input.source) != "-" {
        return None;
    }
    let last = input.tokens.get(*at)?;
    *at += 1;
    (last.tok.text(input.source) == "sealed").then_some(Modifier {
        rank: 7,
        first,
        last,
    })
}

#[must_use]
pub(crate) fn find(input: &Input<'_>) -> Vec<Replacement> {
    let mut replacements = Vec::new();
    let mut at = 0;
    while at < input.tokens.len() {
        let Some(first) = next(input, &mut at) else {
            continue;
        };
        let mut modifiers = vec![first];
        while at < input.tokens.len()
            && let Some(modifier) = next(input, &mut at)
        {
            modifiers.push(modifier);
        }
        if modifiers.is_sorted_by_key(|modifier| modifier.rank) {
            continue;
        }
        let mut ranks: Vec<usize> = modifiers.iter().map(|modifier| modifier.rank).collect();
        ranks.sort_unstable();
        let mut text = String::new();
        for (position, (modifier, rank)) in modifiers.iter().zip(&ranks).enumerate() {
            if position > 0 {
                for tok in input.before(modifier.first) {
                    text.push_str(tok.text(input.source));
                }
            }
            text.push_str(ORDER[*rank]);
            if position + 1 < modifiers.len() {
                for tok in input.after(modifier.last) {
                    text.push_str(tok.text(input.source));
                }
            }
        }
        let last = &modifiers[modifiers.len() - 1];
        replacements.push(Replacement {
            range: modifiers[0].first.tok.start as usize..last.last.tok.end as usize,
            text,
        });
    }
    replacements
}
