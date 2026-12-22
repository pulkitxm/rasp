use std::collections::HashMap;

use super::super::super::super::naming;
use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::{Found, Source};
use super::methods::parameters;

pub(super) fn overloads(options: &mut Options<'_>) -> Check {
    let by_count = options.flag("orderByIncreasingParameterCount", false);
    Box::new(move |source, found| {
        found.run(naming::overloads);
        if by_count {
            for block in source.all(Kind::Objblock) {
                let owner = source.parent_kind(block);
                if !matches!(owner, Some(Kind::EnumConstantDef | Kind::AnnotationDef)) {
                    by_parameter_count(source, block, found);
                }
            }
        }
    })
}

fn by_parameter_count(source: &Source<'_, '_>, block: Ref, found: &mut Found<'_>) {
    let mut counts: HashMap<&str, (usize, bool)> = HashMap::new();
    for method in source.children(block) {
        if source.kind(method) != Kind::MethodDef {
            continue;
        }
        let name = source.name(method);
        let count = parameters(source, method).count();
        let (most, is_wrong) = counts.entry(name).or_insert((count, false));
        *is_wrong |= count < *most;
        *most = count;
        if *is_wrong {
            let message = format!("Order the overloads of `{name}` by their number of parameters");
            found.node(source, method, message);
        }
    }
}
