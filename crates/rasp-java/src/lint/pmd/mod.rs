/*!
Portions of this module are ported from PMD 7.30.0.
Copyright (c) 2003-2009, InfoEther, LLC. All rights reserved.
This product includes software developed in part by support from the Defense Advanced Research
Project Agency (DARPA). See LICENSE-pmd.
*/

mod bestpractices;
mod codestyle;
mod comments;
mod conditionals;
pub mod dataflow;
mod design;
mod documentation;
mod errorprone;
mod expressions;
mod literal;
mod multithreading;
mod paths;
mod performance;
mod printing;
mod report;
mod singletons;
mod suppress;
mod testing;
mod tree;
pub mod types;
mod typing;
mod utility;

use super::File;
use crate::token::SyntaxError;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Violation {
    pub start: (u32, u32),
    pub end: (u32, u32),
    pub rule: &'static str,
    pub priority: u8,
    pub message: String,
}

type Rule = fn(&File<'_>, &mut Vec<Violation>);

const BYTE_ORDER_MARK: char = '\u{feff}';

const GROUPS: &[&[Rule]] = &[
    bestpractices::RULES,
    codestyle::RULES,
    design::RULES,
    dataflow::RULES,
    documentation::RULES,
    errorprone::RULES,
    multithreading::RULES,
    performance::RULES,
];

pub fn check(path: &str, source: &str) -> Result<Vec<Violation>, SyntaxError> {
    let source = source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source);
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
