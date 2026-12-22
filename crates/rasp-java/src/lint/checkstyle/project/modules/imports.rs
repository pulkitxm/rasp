mod control;
mod custom;
mod docs;
mod illegal;
mod order;
mod package;
mod redundant;
mod star;
mod unused;

use super::super::Build;
use super::super::options::Options;
use super::super::source::Source;
use crate::lint::checkstyle::tree::{Kind, Ref};
use std::cmp::Ordering;

pub(in super::super) const CHECKS: &[(&str, Build)] = &[
    ("AvoidStarImport", star::star_import),
    ("AvoidStaticImport", star::static_import),
    ("CustomImportOrder", custom::build),
    ("IllegalImport", illegal::build),
    ("ImportControl", control::build),
    ("ImportOrder", order::build),
    ("OuterTypeFilename", package::outer_type_filename),
    ("PackageDeclaration", package::declaration),
    ("RedundantImport", redundant::build),
    ("UnusedImports", unused::build),
];

const KINDS: [Kind; 3] = [Kind::Import, Kind::StaticImport, Kind::ModuleImport];

struct Import {
    at: Ref,
    kind: Kind,
    parts: Vec<Ref>,
    name: String,
}

impl Import {
    fn is_star(&self) -> bool {
        self.name.ends_with(".*")
    }
}

fn imports(source: &Source<'_, '_>) -> Vec<Import> {
    let children = source.tree.children(source.tree.root());
    children
        .filter(|child| KINDS.contains(&source.kind(*child)))
        .map(|at| {
            let parts = source.full_name(at);
            Import {
                at,
                kind: source.kind(at),
                name: source.join(&parts),
                parts,
            }
        })
        .collect()
}

fn no_tokens(options: &mut Options<'_>) {
    if options.given("tokens").is_some() {
        options.refuse("tokens");
    }
}

fn utf16_order(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}
