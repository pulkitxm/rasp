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
