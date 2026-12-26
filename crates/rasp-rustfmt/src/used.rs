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
    let mut names = BTreeSet::new();
    let mut attribute = 0_usize;
    for (index, word) in words.iter().enumerate() {
        let before = words.get(..index).unwrap_or_default();
        let after = words.get(index.plus(1)..).unwrap_or_default();
        match *word {
            "[" if attribute > 0 || matches!(before, [.., "#"] | [.., "#", "!"]) => {
                attribute = attribute.plus(1);
            }
            "]" => attribute = attribute.saturating_sub(1),
            _ => {}
        }
        if attribute > 0 && !matches!(after, [":", ":", ..]) || is_called(before, after) {
            names.insert(word.strip_prefix("r#").unwrap_or(word).to_owned());
        }
    }
    names
}

pub(crate) fn may_name_an_item(text: &str, name: &str) -> bool {
    let words: Vec<&str> = tokens(text)
        .filter(|(kind, _)| !is_trivia(*kind))
        .map(|(_, token)| token)
        .collect();
    words.windows(3).any(|words| match words {
        [":" | "{" | "," | "use", "*", ";" | "," | "}"] => true,
        ["macro_rules", "!", item] | ["fn" | "macro", item, _] => {
            item.strip_prefix("r#").unwrap_or(item) == name
        }
        _ => false,
    })
}

fn is_called(before: &[&str], after: &[&str]) -> bool {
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
}
