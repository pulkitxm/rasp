mod after;
mod around;
mod before;
mod brackets;
mod empty_lines;
mod generics;
mod line_wrap;
mod pads;
mod sheet;
mod single;
mod text_blocks;
mod wrap;

use super::Rule;
use crate::lint::{File, Finding};
pub use after::unspaced_comments;
pub(super) use empty_lines::Settings;
pub use sheet::Sheet;

pub(super) const RULES: &[Rule] = &[whitespace];

fn whitespace(file: &File<'_>, found: &mut Vec<Finding>) {
    let sheet = Sheet::new(file);
    for check in [
        around::check,
        after::check,
        before::check,
        brackets::check,
        generics::check,
        pads::check,
        wrap::check,
        single::check,
        line_wrap::check,
        text_blocks::check,
        empty_lines::check,
    ] {
        check(&sheet, found);
    }
}

pub(super) fn generic_spaces(file: &File<'_>, found: &mut Vec<Finding>) {
    generics::check(&Sheet::new(file), found);
}

pub(super) fn single_spaces(file: &File<'_>, found: &mut Vec<Finding>) {
    single::check(&Sheet::new(file), found);
}

pub(super) fn case_colon(file: &File<'_>, found: &mut Vec<Finding>) {
    let mut all = Vec::new();
    before::check(&Sheet::new(file), &mut all);
    all.retain(|finding| finding.rule == "NoWhitespaceBeforeCaseDefaultColon");
    found.append(&mut all);
}

pub(super) fn array_brackets(file: &File<'_>, found: &mut Vec<Finding>) {
    brackets::check(&Sheet::new(file), found);
}

pub(super) fn text_blocks(file: &File<'_>, found: &mut Vec<Finding>) {
    text_blocks::check(&Sheet::new(file), found);
}

pub(super) fn tight_bodies(file: &File<'_>) -> Vec<u32> {
    pads::tight_bodies(&Sheet::new(file))
}

pub(super) fn empty_lines(file: &File<'_>, settings: &Settings, found: &mut Vec<Finding>) {
    empty_lines::check_with(&Sheet::new(file), settings, found);
}
