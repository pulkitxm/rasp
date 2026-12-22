use crate::ast::{Data, Flags, Id, Variable};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::dataflow::{Dataflow, is_read};
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::{File, Violation};
use std::cell::OnceCell;

const LOCAL: Kind = ("LocalVariableCouldBeFinal", 3);
const PARAMETER: Kind = ("MethodArgumentCouldBeFinal", 3);

pub fn is_used(file: &File<'_>, variable: Id) -> bool {
    let usages = file.types().usages(variable);
    usages.iter().any(|usage| is_read(file, *usage))
}

fn is_lombok_val(file: &File<'_>, variable: &Variable<'_>) -> bool {
    variable.ty.is_some_and(|ty| {
        tree::simple_name(file, ty) == Some("val")
            && file
                .types()
                .is_exactly(file.types().type_of(ty), "lombok.val")
    })
}

pub fn is_final_local(file: &File<'_>, variable: &Variable<'_>) -> bool {
    tree::flags(file, variable.modifiers).contains(Flags::FINAL) || is_lombok_val(file, variable)
}

struct Flow<'f, 's> {
    file: &'f File<'s>,
    results: OnceCell<Dataflow>,
}

impl Flow<'_, '_> {
    fn is_effectively_final(&self, id: Id, variable: &Variable<'_>) -> bool {
        let file = self.file;
        let usages = file.types().usages(id);
        let mut writes = usages
            .iter()
            .filter(|usage| tree::is_written(file, **usage));
        let is_blank =
            variable.init.is_none() && matches!(tree::role(file, id), Role::Local | Role::ForInit);
        writes.all(|write| {
            is_blank && {
                let results = self.results.get_or_init(|| Dataflow::new(file));
                let reaching = results.reaching(*write);
                reaching.is_none_or(|reaching| !reaching.is_partial && reaching.values.is_empty())
            }
        })
    }

    fn report(&self, run: &[Id], found: &mut Vec<Violation>) {
        let file = self.file;
        for &id in run {
            if let Some(variable) = tree::variable(file, id)
                && is_used(file, id)
                && self.is_effectively_final(id, variable)
            {
                let message = format!("Local variable '{}' could be declared final", variable.name);
                report(file, found, LOCAL, tree::declared_span(file, id), message);
            }
        }
    }
}

pub fn locals(options: &mut Options<'_>) -> Check {
    let ignores_each = options.flag("ignoreForEachDecl", false);
    Box::new(move |file, found| {
        let flow = Flow {
            file,
            results: OnceCell::new(),
        };
        for (id, node) in file.nodes() {
            match &node.data {
                Data::Variable(variable) => {
                    let is_checked = match tree::role(file, id) {
                        Role::Local => true,
                        Role::ForEach => !ignores_each,
                        _ => false,
                    };
                    if is_checked && !is_final_local(file, variable) {
                        flow.report(&[id], found);
                    }
                }
                Data::For { init, .. } => {
                    let is_final = |id: &Id| {
                        tree::variable(file, *id).is_some_and(|variable| {
                            !is_final_local(file, variable)
                                && flow.is_effectively_final(*id, variable)
                        })
                    };
                    if init.iter().all(is_final) {
                        flow.report(init, found);
                    }
                }
                _ => {}
            }
        }
    })
}

pub fn parameters(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for (_, method) in tree::methods(file) {
            if method.body.is_none() || method.compact {
                continue;
            }
            for &param in &method.params {
                let Some(variable) = tree::variable(file, param) else {
                    continue;
                };
                let usages = file.types().usages(param);
                if variable.receiver_name.is_none()
                    && !tree::explicit(file, param, Flags::FINAL)
                    && is_used(file, param)
                    && !usages.iter().any(|usage| tree::is_written(file, *usage))
                {
                    let message = format!(
                        "Parameter '{}' is not assigned and could be declared final",
                        variable.name
                    );
                    report(
                        file,
                        found,
                        PARAMETER,
                        tree::declared_span(file, param),
                        message,
                    );
                }
            }
        }
    })
}

pub fn is_inferred(file: &File<'_>, variable: Id) -> bool {
    let Some(ty) = tree::variable(file, variable).map(|variable| variable.ty) else {
        return false;
    };
    let types = file.types();
    ty.is_none_or(|ty| {
        let is_lombok = |name| types.is_exactly(types.type_of(ty), name);
        matches!(tree::simple_name(file, ty), Some("val" | "var"))
            && (is_lombok("lombok.val") || is_lombok("lombok.var"))
    })
}
