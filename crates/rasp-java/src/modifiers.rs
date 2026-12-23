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
    name: &'static str,
    first: &'i Token,
    last: &'i Token,
}

fn rank(text: &str) -> Option<(usize, &'static str)> {
    ORDER
        .iter()
        .copied()
        .enumerate()
        .find(|(_, modifier)| *modifier == text)
}

fn next<'i>(input: &'i Input<'_>, at: &mut usize) -> Option<Modifier<'i>> {
    let first = &input.tokens[*at];
    *at += 1;
    if first.tok.text(input.source) != "non" {
        let (rank, name) = rank(first.tok.text(input.source))?;
        return Some(Modifier {
            rank,
            name,
            first,
            last: first,
        });
    }
    let dash = input.tokens.find(*at)?;
    *at += 1;
    if dash.tok.text(input.source) != "-" {
        return None;
    }
    let last = input.tokens.find(*at)?;
    *at += 1;
    (last.tok.text(input.source) == "sealed").then_some(Modifier {
        rank: 7,
        name: "non-sealed",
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
        let mut ranks: Vec<(usize, &str)> = modifiers
            .iter()
            .map(|modifier| (modifier.rank, modifier.name))
            .collect();
        ranks.sort_unstable();
        let mut text = String::new();
        for (position, (modifier, (_, name))) in modifiers.iter().zip(&ranks).enumerate() {
            if position > 0 {
                for tok in input.before(modifier.first) {
                    text.push_str(tok.text(input.source));
                }
            }
            text.push_str(name);
            if position + 1 < modifiers.len() {
                for tok in input.after(modifier.last) {
                    text.push_str(tok.text(input.source));
                }
            }
        }
        let (Some(head), Some(last)) = (modifiers.first(), modifiers.last()) else {
            continue;
        };
        replacements.push(Replacement {
            range: head.first.tok.start as usize..last.last.tok.end as usize,
            text,
        });
    }
    replacements
}
