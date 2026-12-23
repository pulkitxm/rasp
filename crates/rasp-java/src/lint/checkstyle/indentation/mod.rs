mod checker;
mod declarations;
mod expressions;
mod levels;
mod statements;

pub(super) use expressions::mark;

use super::Rule;
use crate::lint::{File, Finding};
pub(super) use levels::Steps;

pub(super) const RULES: &[Rule] = &[indentation];

fn indentation(file: &File<'_>, found: &mut Vec<Finding>) {
    check(file, Steps::GOOGLE, found);
}

pub(super) fn check(file: &File<'_>, by: Steps, found: &mut Vec<Finding>) {
    checker::Checker::new(file, by, found).run();
}
