use super::cond::{Cond, Operand, tests};
use crate::lint::tree::{Id, Tree};

pub(in crate::lint) fn operand_depths(tree: &Tree<'_>) -> Vec<(Id, usize)> {
    let mut found = Vec::new();
    for test in tests(tree) {
        gather(&test.cond, usize::from(test.double), &mut found);
    }
    found
}

fn gather(cond: &Cond<'_>, depth: usize, found: &mut Vec<(Id, usize)>) {
    let mut add = |operand: &Operand<'_>| found.push((operand.id, depth + 1));
    match cond {
        Cond::Word(x) | Cond::Unary(_, x) => add(x),
        Cond::Binary(_, x, y) => {
            add(x);
            add(y);
        }
        Cond::Not(_, x) | Cond::Group(x) => gather(x, depth + 1, found),
        Cond::And(_, x, y) | Cond::Or(_, x, y) => {
            gather(x, depth + 1, found);
            gather(y, depth + 1, found);
        }
    }
}
