use super::{Edits, Owners};
use crate::ast::Node;
use crate::config::Place;
use crate::lint::fix::Edit;
use crate::lint::rules::directives;
use crate::lint::{Finding, Linter};

impl Linter<'_> {
    pub(super) fn relative_import(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let uri = owners.exact(self.ast, finding, |node| {
            matches!(
                node,
                Node::SimpleStringLiteral(_) | Node::AdjacentStrings(_)
            )
        })?;
        let uri = self.ast.string_value(uri)?;
        let Place::File(file) = self.settings.place(&uri, self.path) else {
            return None;
        };
        let uri = self.settings.package_uri(&file, self.path)?;
        let edit = Edit::replace(finding.start, finding.end, format!("'{uri}'"));
        Some(vec![edit])
    }

    pub(super) fn without_library_name(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let keeps_its_parts = directives(ast).all(|directive| {
            let Node::PartDirective(part) = ast.node(directive) else {
                return true;
            };
            let uri = ast.string_value(part.uri);
            let place = uri.map(|uri| self.settings.place(&uri, self.path));
            matches!(place, Some(Place::File(part))
                if self.libraries.names_its_library_by_uri(&part))
        });
        let library = owners
            .exact(ast, finding, |_| true)
            .filter(|_| keeps_its_parts)?;
        let start = self.stop(ast.previous(ast.begin(library)));
        let end = self.token_start(ast.next(ast.end(library)));
        Some(vec![Edit::delete(start, end)])
    }
}
