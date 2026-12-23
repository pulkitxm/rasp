use std::collections::BTreeSet;

use crate::ast::{BinaryOp, Data, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::expressions::accessed;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::types::Constant;
use crate::lint::pmd::{File, Violation};

const CATCH: Kind = ("AvoidReassigningCatchVariables", 3);
const LOOP: Kind = ("AvoidReassigningLoopVariables", 3);
const PARAMETER: Kind = ("AvoidReassigningParameters", 2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Allowed {
    Nothing,
    Some,
    All,
}

fn report_loop(file: &File<'_>, usage: Id, found: &mut Vec<Violation>) {
    let name = accessed(file, usage).unwrap_or_default();
    let message = format!("Avoid reassigning the loop control variable '{name}'");
    report(file, found, LOOP, tree::location(file, usage), message);
}

pub(super) fn catch_variables(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, variable) in tree::variables(file) {
        if tree::role(file, id) != Role::CatchParameter {
            continue;
        }
        for usage in file.types().usages(id).iter() {
            if tree::is_written(file, *usage) {
                let message = format!("Avoid reassigning caught exception '{}'", variable.name);
                report(file, found, CATCH, tree::location(file, *usage), message);
            }
        }
    }
}

pub(super) fn parameters(file: &File<'_>, found: &mut Vec<Violation>) {
    for (_, method) in tree::methods(file).filter(|(_, method)| !method.compact) {
        for param in &method.params {
            let usages = file.types().usages(*param);
            let written = usages.iter().find(|usage| tree::is_written(file, **usage));
            if let Some(usage) = written {
                let name = accessed(file, *usage).unwrap_or_default();
                let message = format!("Avoid reassigning parameters such as '{name}'");
                report(
                    file,
                    found,
                    PARAMETER,
                    tree::location(file, *usage),
                    message,
                );
            }
        }
    }
}

pub(super) fn loop_variables(options: &mut Options<'_>) -> Check {
    let choices = [
        ("deny", Allowed::Nothing),
        ("firstOnly", Allowed::Some),
        ("allow", Allowed::All),
    ];
    let in_each = options.choice("foreachReassign", Allowed::Nothing, &choices);
    let choices = [
        ("deny", Allowed::Nothing),
        ("skip", Allowed::Some),
        ("allow", Allowed::All),
    ];
    let in_for = options.choice("forReassign", Allowed::Nothing, &choices);
    Box::new(move |file, found| {
        for (id, node) in file.nodes() {
            match &node.data {
                Data::ForEach { variable, .. } if in_each != Allowed::All => {
                    each_variable(file, *variable, in_each == Allowed::Some, found);
                }
                Data::For {
                    init, update, body, ..
                } => match in_for {
                    Allowed::Nothing => for_variables(file, init, update, found),
                    Allowed::Some => {
                        let mut walk = Walk::new(file, id, init);
                        _ = walk.roam_body(*body, found);
                    }
                    Allowed::All => {}
                },
                _ => {}
            }
        }
    })
}

fn each_variable(file: &File<'_>, variable: Id, skips_first: bool, found: &mut Vec<Violation>) {
    let usages = file.types().usages(variable);
    for (at, usage) in usages.iter().enumerate() {
        if tree::is_written(file, *usage) && !(skips_first && at == 0) {
            report_loop(file, *usage, found);
        }
    }
}

fn for_variables(file: &File<'_>, init: &[Id], update: &[Id], found: &mut Vec<Violation>) {
    for variable in init {
        for usage in file.types().usages(*variable).iter() {
            if tree::is_written(file, *usage)
                && !updating(file, *usage).is_some_and(|step| update.contains(&step))
            {
                report_loop(file, *usage, found);
            }
        }
    }
}

fn updating(file: &File<'_>, usage: Id) -> Option<Id> {
    let mut child = usage;
    for above in file.ancestors(usage) {
        if matches!(file.data(above), Data::For { update, .. } if update.contains(&child)) {
            return Some(child);
        }
        child = above;
    }
    None
}

struct Walk<'f, 's> {
    file: &'f File<'s>,
    names: BTreeSet<&'s str>,
    labels: BTreeSet<&'s str>,
    state: State,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent setting or fact"
)]
#[derive(Debug, Clone, Copy)]
struct State {
    is_guarded: bool,
    hides_break: bool,
    hides_continue: bool,
    may_exit: bool,
}

impl<'f, 's> Walk<'f, 's> {
    fn new(file: &'f File<'s>, id: Id, init: &[Id]) -> Self {
        let names = init
            .iter()
            .filter_map(|id| Some(tree::variable(file, *id)?.name));
        let labels = file
            .ancestors(id)
            .map_while(|above| match file.data(above) {
                Data::Labeled { label, .. } => Some(*label),
                _ => None,
            });
        Self {
            file,
            names: names.collect(),
            labels: labels.collect(),
            state: State {
                is_guarded: false,
                hides_break: false,
                hides_continue: false,
                may_exit: false,
            },
        }
    }

    fn roam_body(&mut self, body: Id, found: &mut Vec<Violation>) -> bool {
        match self.file.data(body) {
            Data::Block { statements, .. } => self.roam(statements, found),
            _ => self.roam(&[body], found),
        }
    }

    fn within(
        &mut self,
        state: State,
        roam: impl FnOnce(&mut Self, &mut Vec<Violation>) -> bool,
        found: &mut Vec<Violation>,
    ) {
        let outer = std::mem::replace(&mut self.state, state);
        let may_exit = roam(self, found);
        self.state = outer;
        self.state.may_exit |= may_exit;
    }

    fn jumps(&self, label: Option<&str>, is_hidden: bool) -> bool {
        label.is_some_and(|label| self.labels.contains(label)) || !is_hidden
    }

    fn roam(&mut self, statements: &[Id], found: &mut Vec<Violation>) -> bool {
        let file = self.file;
        let fresh = State {
            is_guarded: true,
            may_exit: false,
            ..self.state
        };
        let inner = State {
            hides_break: true,
            hides_continue: true,
            ..fresh
        };
        for id in statements {
            match file.data(*id) {
                Data::Throw { .. } | Data::Return { .. } => return true,
                Data::Break { label } => return self.jumps(*label, self.state.hides_break),
                Data::Continue { label } => return self.jumps(*label, self.state.hides_continue),
                Data::For {
                    init,
                    condition,
                    update,
                    body,
                } => {
                    for part in init.iter().chain(condition).chain(update) {
                        self.check(*part, found);
                    }
                    self.within(inner, |walk, found| walk.roam_body(*body, found), found);
                }
                Data::ForEach {
                    expr: part, body, ..
                }
                | Data::While {
                    condition: part,
                    body,
                }
                | Data::DoWhile {
                    condition: part,
                    body,
                } => {
                    self.check(*part, found);
                    self.within(inner, |walk, found| walk.roam_body(*body, found), found);
                }
                Data::Switch { selector, cases } => {
                    self.check(*selector, found);
                    let state = State {
                        hides_continue: false,
                        ..inner
                    };
                    self.within(state, |walk, found| walk.roam(cases, found), found);
                }
                Data::If {
                    condition,
                    then,
                    otherwise,
                } => {
                    self.check(*condition, found);
                    self.within(fresh, |walk, found| walk.roam_body(*then, found), found);
                    if let Some(otherwise) = otherwise {
                        let state = State {
                            is_guarded: self.state.is_guarded,
                            ..fresh
                        };
                        let roam = |walk: &mut Self, found: &mut Vec<Violation>| {
                            walk.roam_body(*otherwise, found)
                        };
                        self.within(state, roam, found);
                    }
                }
                Data::Class(_) => {}
                data if data.is_expression() => self.check(*id, found),
                data => {
                    let mut children = Vec::new();
                    data.children(&mut |child| children.push(child));
                    let before = self.state.may_exit;
                    self.state.may_exit = self.roam(&children, found) || before;
                }
            }
        }
        self.state.may_exit
    }

    fn check(&self, root: Id, found: &mut Vec<Violation>) {
        let file = self.file;
        let only_writes = self.state.is_guarded || self.state.may_exit;
        for id in tree::descendants(file, root, false) {
            let is_wanted = accessed(file, id).is_some_and(|name| self.names.contains(name))
                && tree::is_written(file, id);
            let is_reported = is_wanted
                && if only_writes {
                    !is_step(file, id)
                } else {
                    !matches!(tree::parent_data(file, id), Some(Data::Assignment { .. }))
                };
            if is_reported {
                report_loop(file, id, found);
            }
        }
    }
}

fn is_step(file: &File<'_>, usage: Id) -> bool {
    match tree::parent_data(file, usage) {
        Some(Data::CompoundAssignment { op, value, .. }) => {
            matches!(op, BinaryOp::Plus | BinaryOp::Minus) && is_one(file, *value)
        }
        Some(Data::Assignment { value, .. }) => {
            let Data::Binary {
                op: op @ (BinaryOp::Plus | BinaryOp::Minus),
                left,
                right,
            } = tree::stripped(file, *value)
            else {
                return false;
            };
            let name = accessed(file, usage);
            let is_own = |id: Id| accessed(file, tree::strip(file, id)) == name;
            is_own(*left) && is_one(file, *right)
                || *op == BinaryOp::Plus && is_one(file, *left) && is_own(*right)
        }
        _ => true,
    }
}

fn is_one(file: &File<'_>, id: Id) -> bool {
    let Some(folded) = file.types().constant(tree::strip(file, id)) else {
        return false;
    };
    let is_equal = match folded.value {
        Constant::Bool(_) | Constant::Char(_) | Constant::Text(_) | Constant::Array(_) => false,
        Constant::Float(_) | Constant::Double(_) => (1.0..2.0).contains(&folded.value.double()),
        _ => folded.value.long() & 0xffff_ffff == 1,
    };
    is_equal && folded.is_constant
}
