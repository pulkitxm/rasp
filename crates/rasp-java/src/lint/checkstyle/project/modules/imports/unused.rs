use std::collections::HashSet;

use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::{imports, no_tokens};
use crate::lint::checkstyle::tree::{Kind, Ref};

pub(super) fn build(options: &mut Options<'_>) -> Check {
    no_tokens(options);
    let reads_docs = options.flag("processJavadoc", true);
    Box::new(move |source, found| {
        let imports = imports(source);
        let used = used(source, reads_docs);
        for import in imports {
            if import.is_star() || import.kind == Kind::ModuleImport {
                continue;
            }
            let last = import.parts.last().map_or("", |last| source.text(*last));
            if !used.contains(last)
                && let Some(first) = import.parts.first()
            {
                let message = format!("The import `{}` is not used", import.name);
                found.node(source, *first, message);
            }
        }
    })
}

fn used<'s>(source: &Source<'_, 's>, _reads_docs: bool) -> HashSet<&'s str> {
    let nodes = source.tree.walk();
    nodes
        .filter(|at| source.kind(*at) == Kind::Ident && is_use(source, *at))
        .map(|at| source.text(at))
        .collect()
}

fn is_use(source: &Source<'_, '_>, ident: Ref) -> bool {
    match source.parent_kind(ident) {
        Some(Kind::Dot) => source.previous(ident).is_none(),
        Some(Kind::MethodDef) => false,
        _ => true,
    }
}
