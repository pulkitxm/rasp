mod blocks;
mod indentation;
mod javadoc;
mod lines;
mod naming;
mod siblings;
mod suppress;
mod text;
mod whitespace;

use super::{File, Finding};
use crate::token::SyntaxError;

type Rule = fn(&File<'_>, &mut Vec<Finding>);

const GROUPS: &[&[Rule]] = &[
    lines::RULES,
    text::RULES,
    blocks::RULES,
    whitespace::RULES,
    indentation::RULES,
    naming::RULES,
    javadoc::RULES,
];

pub fn check(path: &str, source: &str) -> Result<Vec<Finding>, SyntaxError> {
    let file = File::new(path, source)?;
    let mut found = Vec::new();
    for rule in GROUPS.iter().copied().flatten() {
        rule(&file, &mut found);
    }
    suppress::filter(&file, &mut found);
    found.sort();
    found.dedup();
    Ok(found)
}
