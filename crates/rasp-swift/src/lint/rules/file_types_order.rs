use std::path::Path;

use super::Rule;
use crate::lint::declarations::{TypeDeclaration, statements_with_conditional};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::ordering::{Ordered, configured_order, misplaced};
use crate::lint::report::Report;
use crate::syntax::{Syntax, SyntaxKind, TypeAliasDeclSyntax};

pub const RULE: Rule = Rule::warning("file_types_order", check).opt_in();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FileType {
    SupportingType,
    MainType,
    Extension,
    PreviewProvider,
    LibraryContentProvider,
}

impl Ordered for FileType {
    const ALL: &'static [Self] = &[
        Self::SupportingType,
        Self::MainType,
        Self::Extension,
        Self::PreviewProvider,
        Self::LibraryContentProvider,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::SupportingType => "supporting_type",
            Self::MainType => "main_type",
            Self::Extension => "extension",
            Self::PreviewProvider => "preview_provider",
            Self::LibraryContentProvider => "library_content_provider",
        }
    }
}

struct Declaration<'a> {
    name: &'a str,
    keyword: usize,
    body_length: usize,
    file_type: FileType,
    kind: SyntaxKind,
}

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let order = configured_order(options).unwrap_or_else(|| {
        report.severity = RULE.severity;
        FileType::ALL.iter().map(|kind| vec![*kind]).collect()
    });
    let mut declarations: Vec<_> = statements_with_conditional(file.root.statements())
        .into_iter()
        .filter_map(|statement| declaration(file, statement))
        .collect();
    let Some(main) = main_type(file.path, &declarations) else {
        return;
    };
    declarations[main].file_type = FileType::MainType;
    let types: Vec<_> = declarations
        .iter()
        .map(|declaration| declaration.file_type)
        .collect();
    for misplaced in misplaced(&types, &order) {
        report.at(
            declarations[misplaced.index].keyword,
            misplaced.reason("file type(s)"),
        );
    }
}

fn declaration<'a>(file: &File<'a>, node: Syntax<'a>) -> Option<Declaration<'a>> {
    if let Some(alias) = node.as_::<TypeAliasDeclSyntax<'_>>() {
        return Some(Declaration {
            name: alias.name().text(),
            keyword: alias.typealias_keyword().start_position(),
            body_length: 0,
            file_type: FileType::SupportingType,
            kind: node.kind(),
        });
    }
    let declaration = TypeDeclaration::new(node)?;
    let file_type = if node.kind() == SyntaxKind::ExtensionDecl {
        FileType::Extension
    } else if declaration.inherits_from("PreviewProvider") {
        FileType::PreviewProvider
    } else if declaration.inherits_from("LibraryContentProvider") {
        FileType::LibraryContentProvider
    } else {
        FileType::SupportingType
    };
    let body = declaration.members.parent()?;
    Some(Declaration {
        name: file.text(declaration.name),
        keyword: declaration.keyword.start_position(),
        body_length: file.text(body).len(),
        file_type,
        kind: node.kind(),
    })
}

fn main_type(path: &Path, declarations: &[Declaration<'_>]) -> Option<usize> {
    let file_name = path.file_name()?.to_str()?.replace(".swift", "");
    let named = declarations
        .iter()
        .position(|declaration| declaration.name == file_name);
    if let Some(named) = named {
        let is_extension = declarations[named].file_type == FileType::Extension;
        return (!is_extension).then_some(named);
    }
    declarations
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, declaration)| {
            declaration.file_type == FileType::SupportingType
                && matches!(
                    declaration.kind,
                    SyntaxKind::ActorDecl
                        | SyntaxKind::ClassDecl
                        | SyntaxKind::EnumDecl
                        | SyntaxKind::StructDecl
                )
        })
        .max_by_key(|(_, declaration)| declaration.body_length)
        .map(|(index, _)| index)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::lint::lint;
    use crate::lint::testing::{configuration, positions};

    const RULE: &str = "file_types_order";

    fn lines(name: &str, source: &str) -> Vec<usize> {
        lint(Path::new(name), source, &configuration(RULE, "{}"))
            .expect("the source is valid")
            .iter()
            .map(|violation| violation.location.line)
            .collect()
    }

    #[test]
    fn the_name_of_the_file_selects_the_main_type() {
        let source = "struct A {}\nstruct B { let c = 1 }\n";
        assert_eq!(lines("A.swift", source), [1]);
        assert!(lines("B.swift", source).is_empty());
        assert!(lines("C.swift", source).is_empty());
    }

    #[test]
    fn a_file_named_after_an_extension_has_no_main_type() {
        let source = "extension A {}\nstruct B {}\nstruct C {}\n";
        assert!(lines("A.swift", source).is_empty());
        assert_eq!(lines("D.swift", source), [1, 2]);
    }

    #[test]
    fn the_first_of_the_longest_types_is_the_main_type() {
        let source = "struct A {}\nstruct B { let c = 1 }\nstruct D { let c = 2 }\n";
        assert_eq!(positions(RULE, source), [(2, 1)]);
    }
}
