use super::support::{is_concatenation, is_loop, is_string};
use crate::ast::{Data, Id};
use crate::lint::pmd::expressions::refers;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::{File, Violation};

const RULE: Kind = ("UseStringBufferForStringAppends", 3);

pub(super) fn repeated(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, variable) in tree::variables(file) {
        let role = tree::role(file, id);
        if variable.enum_constant || role == Role::ForEach || !is_string(file, id) {
            continue;
        }
        let is_loop_only = matches!(role, Role::Field | Role::Parameter | Role::LambdaParameter);
        check(file, id, is_loop_only, found);
    }
}

#[expect(
    clippy::useless_let_if_seq,
    reason = "the statements read in the order they apply"
)]
fn check(file: &File<'_>, variable: Id, is_loop_only: bool, found: &mut Vec<Violation>) {
    let mut additions = 0;
    let mut outside = Vec::new();
    for usage in file.types().usages(variable).iter() {
        let is_repeated = file
            .ancestors(*usage)
            .any(|above| is_loop(file.data(above)));
        if is_loop_only && !is_repeated {
            continue;
        }
        let mut is_reset = false;
        if let Some((value, is_compound)) = assignment_around(file, *usage) {
            let own = own_operands(file, value, variable);
            additions += usize::from(is_compound) + own;
            is_reset = !is_compound && own == 0;
        }
        if is_reset || !tree::is_written(file, *usage) {
            continue;
        }
        if is_repeated {
            add(file, *usage, found);
        } else {
            outside.push(*usage);
        }
    }
    if additions > 1 {
        for usage in outside {
            add(file, usage, found);
        }
    }
}

fn add(file: &File<'_>, usage: Id, found: &mut Vec<Violation>) {
    let message = "Prefer StringBuilder (non-synchronized) or StringBuffer (synchronized) over += for concatenating strings";
    report(file, found, RULE, tree::location(file, usage), message);
}

fn assignment_around(file: &File<'_>, usage: Id) -> Option<(Id, bool)> {
    match tree::parent_data(file, usage)? {
        Data::Assignment { value, .. } => Some((*value, false)),
        Data::CompoundAssignment { value, .. } => Some((*value, true)),
        _ => None,
    }
}

fn own_operands(file: &File<'_>, value: Id, variable: Id) -> usize {
    let mut own = 0;
    let mut pending = vec![value];
    while let Some(id) = pending.pop() {
        let id = tree::strip(file, id);
        if let Data::Binary { left, right, .. } = file.data(id)
            && is_concatenation(file, id)
        {
            pending.extend([*left, *right]);
        } else if refers(file, id, variable) {
            own += 1;
        }
    }
    own
}
