use super::number;
use crate::ast::{Data, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::File;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;

const RULE: Kind = ("TooManyStaticImports", 3);

fn static_imports(file: &File<'_>) -> Vec<Id> {
    let imports = file.nodes().filter_map(|(_, node)| match &node.data {
        Data::CompilationUnit { imports, .. } => Some(imports),
        _ => None,
    });
    let is_static = |id: &Id| {
        matches!(
            file.data(*id),
            Data::Import {
                is_static: true,
                ..
            }
        )
    };
    imports.flatten().copied().filter(is_static).collect()
}

pub(super) fn too_many_static(options: &mut Options<'_>) -> Check {
    let maximum = number(options, "maximumStaticImports", 4, 0..=100);
    Box::new(move |file, found| {
        let imports = static_imports(file);
        if let Some(first) = imports.first().filter(|_| imports.len() > maximum) {
            let message = "Too many static imports may lead to messy code";
            report(file, found, RULE, tree::span(file, *first), message);
        }
    })
}
