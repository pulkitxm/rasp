use std::collections::HashMap;

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;

pub(super) fn unused_catch_parameter(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for (parameter, name) in unused(source, Kind::LiteralCatch) {
            let message = format!("The caught `{name}` is unused, name it `_`");
            found.node(source, parameter, message);
        }
    })
}

pub(super) fn unused_lambda_parameter(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        for (parameter, name) in unused(source, Kind::Lambda) {
            let at = source.child(parameter, Kind::Ident).unwrap_or(parameter);
            let message = format!("The lambda parameter `{name}` is unused, name it `_`");
            found.node(source, at, message);
        }
    })
}

enum Step {
    Enter(Ref),
    Leave(Ref),
}

fn unused<'s>(source: &Source<'_, 's>, owner: Kind) -> Vec<(Ref, &'s str)> {
    let mut unused = Vec::new();
    let mut open: HashMap<&str, Vec<bool>> = HashMap::new();
    let mut steps = vec![Step::Enter(source.tree.root())];
    while let Some(step) = steps.pop() {
        match step {
            Step::Leave(at) => {
                for (parameter, name) in parameters(source, at) {
                    let is_used = open.get_mut(name).and_then(Vec::pop);
                    if is_used == Some(false) && name != "_" {
                        unused.push((parameter, name));
                    }
                }
            }
            Step::Enter(at) => {
                let kind = source.kind(at);
                if kind == Kind::Ident
                    && is_use(source, at, owner)
                    && let Some(is_used) =
                        open.get_mut(source.text(at)).and_then(|all| all.last_mut())
                {
                    *is_used = true;
                }
                if kind == owner {
                    for (_, name) in parameters(source, at) {
                        open.entry(name).or_default().push(false);
                    }
                    steps.push(Step::Leave(at));
                }
                let first = steps.len();
                steps.extend(source.children(at).map(Step::Enter));
                if let Some(added) = steps.get_mut(first..) {
                    added.reverse();
                }
            }
        }
    }
    unused
}

pub(super) fn parameters<'s>(source: &Source<'_, 's>, owner: Ref) -> Vec<(Ref, &'s str)> {
    let list = source.child(owner, Kind::Parameters).unwrap_or(owner);
    let mut parameters: Vec<_> = source
        .children(list)
        .filter(|at| source.kind(*at) == Kind::ParameterDef)
        .map(|parameter| (parameter, source.name(parameter)))
        .collect();
    let bare = source.first(owner).filter(|_| parameters.is_empty());
    let bare = bare.filter(|at| source.kind(*at) == Kind::Ident);
    parameters.extend(bare.map(|name| (name, source.text(name))));
    parameters
}

fn is_use(source: &Source<'_, '_>, name: Ref, owner: Kind) -> bool {
    let Some(above) = source.parent(name) else {
        return false;
    };
    match source.kind(above) {
        Kind::Type | Kind::LiteralNew | Kind::MethodCall => false,
        Kind::Dot => source.previous(name).is_none(),
        Kind::Assign => source.next(name).is_none(),
        Kind::Lambda => owner != Kind::Lambda || source.previous(name).is_some(),
        Kind::ParameterDef => {
            owner != Kind::Lambda && source.parent_kind(above) != Some(Kind::LiteralCatch)
        }
        _ => true,
    }
}
