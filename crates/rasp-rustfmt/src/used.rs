/*! Written for rasp, not ported. MIT OR Apache-2.0, see `NOTICE`. */

use std::collections::BTreeSet;

use crate::count::Count;
use crate::verify::{is_trivia, tokens};

#[derive(Clone, Copy)]
pub(crate) enum Used<'a> {
    Everywhere,
    Here(&'a BTreeSet<String>),
}

impl Used<'_> {
    pub(crate) fn may_be_a_function(self, name: &str) -> bool {
        match self {
            Self::Everywhere => true,
            Self::Here(names) => names.contains(name.strip_prefix("r#").unwrap_or(name)),
        }
    }
}

pub(crate) fn functions_and_macros(text: &str) -> BTreeSet<String> {
    let words: Vec<&str> = tokens(text)
        .filter(|(kind, _)| !is_trivia(*kind))
        .map(|(_, token)| token)
        .collect();
    let is_used = |index: usize| {
        let before = words.get(..index).unwrap_or_default();
        let after = words.get(index.plus(1)..).unwrap_or_default();
        if matches!(before, [.., "#", "["] | [.., "#", "!", "["]) {
            return !matches!(after, [":", ":", ..]);
        }
        let is_another = match before {
            [.., ".", "."] | [.., "self" | "super" | "crate", ":", ":"] => false,
            [.., "." | "fn"] | [.., ":", ":"] => true,
            _ => false,
        };
        !is_another
            && matches!(
                after,
                ["(", ..] | ["!", "(" | "[" | "{", ..] | [":", ":", "<", ..]
            )
    };
    words
        .iter()
        .enumerate()
        .filter(|(index, _)| is_used(*index))
        .map(|(_, word)| word.strip_prefix("r#").unwrap_or(word).to_owned())
        .collect()
}
