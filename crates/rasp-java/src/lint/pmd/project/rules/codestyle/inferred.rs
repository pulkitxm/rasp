use super::finals::is_inferred;
use crate::ast::{Data, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::File;
use crate::lint::pmd::expressions::constructor_call;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role};

const RULE: Kind = ("UseExplicitTypes", 3);

pub(super) fn hidden_types(options: &mut Options<'_>) -> Check {
    let allows_literals = options.flag("allowLiterals", false);
    let allows_constructors = options.flag("allowCtors", false);
    let allows_casts = options.flag("allowCasts", false);
    let allows_loops = options.flag("allowLoopVariable", false);
    if options.number("allowLongTypeNames", 0) != 0 {
        options.refuse("allowLongTypeNames");
    }
    Box::new(move |file, found| {
        for (id, variable) in tree::variables(file) {
            let role = tree::role(file, id);
            let is_local = matches!(
                role,
                Role::Local | Role::ForInit | Role::ForEach | Role::Resource
            );
            if !is_local || !is_inferred(file, id) || allows_loops && role == Role::ForEach {
                continue;
            }
            let init = variable.init.map(|init| tree::strip(file, init));
            let is_allowed = init.is_some_and(|init| {
                allows_literals && has_literal(file, init)
                    || allows_constructors && constructor_call(file, init).is_some()
                    || allows_casts && matches!(file.data(init), Data::TypeCast { .. })
            });
            if !is_allowed {
                report(
                    file,
                    found,
                    RULE,
                    tree::name_span(file, id),
                    "Use Explicit Types",
                );
            }
        }
    })
}

fn has_literal(file: &File<'_>, init: Id) -> bool {
    let is_literal = |id: Id| matches!(file.data(id), Data::Literal { .. });
    is_literal(init)
        || !tree::is_boundary(file, init)
            && tree::descendants(file, init, false)
                .into_iter()
                .any(is_literal)
}
