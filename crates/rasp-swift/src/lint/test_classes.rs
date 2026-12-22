use super::declarations::{inherited_names, is_declaration};
use super::file::File;
use super::options::Options;
use crate::syntax::ClassDeclSyntax;

const DEFAULT_PARENTS: [&str; 2] = ["QuickSpec", "XCTestCase"];

pub struct TestParents(Vec<String>);

impl TestParents {
    pub fn new(options: &Options) -> Self {
        let mut names = options.strings("test_parent_classes").unwrap_or_default();
        names.extend(DEFAULT_PARENTS.iter().map(ToString::to_string));
        Self(names)
    }

    pub fn has_child(&self, class: ClassDeclSyntax<'_>) -> bool {
        inherited_names(class.inheritance_clause())
            .any(|name| self.0.iter().any(|parent| parent == name))
    }

    pub fn top_level_children<'a>(
        &self,
        file: &File<'a>,
    ) -> impl Iterator<Item = ClassDeclSyntax<'a>> {
        file.nodes::<ClassDeclSyntax<'_>>()
            .filter(|class| self.has_child(*class) && !class.ancestors().any(is_declaration))
    }
}
