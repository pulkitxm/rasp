use std::collections::HashSet;

use super::super::super::Check;
use super::super::super::options::Options;
use super::{imports, no_tokens};
use crate::lint::checkstyle::tree::Kind;

pub(super) fn build(options: &mut Options<'_>) -> Check {
    no_tokens(options);
    Box::new(|source, found| {
        let package = source.child(source.tree.root(), Kind::PackageDef);
        let package = package.map(|at| source.join(&source.full_name(at)));
        let mut seen = HashSet::new();
        for import in imports(source) {
            let owner = import.name.rsplit_once('.').map(|(owner, _)| owner);
            let is_known = import.kind == Kind::Import
                && owner.is_some()
                && (owner == Some("java.lang") || owner == package.as_deref());
            if is_known {
                let message = format!("`{}` is known without an import", import.name);
                found.node(source, import.at, message);
            }
            let name = import.name.clone();
            if !seen.insert((import.kind, import.name)) {
                found.node(source, import.at, format!("`{name}` is imported twice"));
            }
        }
    })
}
