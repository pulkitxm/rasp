mod checker;
mod declarations;
mod expressions;
mod levels;
mod statements;

use super::Rule;
use crate::lint::{File, Finding};

pub(super) const RULES: &[Rule] = &[indentation];

fn indentation(file: &File<'_>, found: &mut Vec<Finding>) {
    checker::Checker::new(file, found).run();
}
