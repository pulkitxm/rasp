use super::{FormatRule, Promise};
use crate::format::config::FileScopedAccessLevel;
use crate::format::context::Context;
use crate::format::convenience::{contains_modifier, with_children, with_layout};
use crate::syntax::{
    ClassDeclSyntax, CodeBlockItemListSyntax, CodeBlockItemSyntax, DeclModifierListSyntax,
    DeclModifierSyntax, EnumDeclSyntax, FunctionDeclSyntax, IfConfigClauseSyntax,
    IfConfigDeclSyntax, Keyword, Kinds, ProtocolDeclSyntax, Raw, SourceFileSyntax,
    StructDeclSyntax, Syntax, SyntaxCollection, SyntaxKind, SyntaxRewriter, TypeAliasDeclSyntax,
    VariableDeclSyntax,
};

pub struct FileScopedDeclarationPrivacy<'a> {
    context: &'a Context<'a>,
}

impl<'a> FormatRule<'a> for FileScopedDeclarationPrivacy<'a> {
    const NAME: &'static str = "FileScopedDeclarationPrivacy";
    const CHANGES: Kinds = Kinds::of(&[SyntaxKind::SourceFile]);
    const PROMISE: Promise = Promise::SameWordsBut(&["private", "fileprivate"]);

    fn new(context: &'a Context<'a>) -> Self {
        Self { context }
    }

    fn context(&self) -> &'a Context<'a> {
        self.context
    }

    fn visit_node(&mut self, node: Syntax<'a>) -> Syntax<'a> {
        let Some(source_file) = node.as_::<SourceFileSyntax<'a>>() else {
            return self.visit_children(node);
        };
        let statements = self.rewritten_code_block_items(source_file.statements());
        with_children(node, &[(SourceFileSyntax::STATEMENTS, Some(statements))])
    }
}

impl<'a> FileScopedDeclarationPrivacy<'a> {
    fn rewritten_code_block_items(&self, items: CodeBlockItemListSyntax<'a>) -> Syntax<'a> {
        let new_items: Vec<_> = items
            .iter()
            .map(|item| Some(self.rewritten_code_block_item(item).raw()))
            .collect();
        with_layout(*items, &new_items)
    }

    fn rewritten_code_block_item(&self, item: CodeBlockItemSyntax<'a>) -> Syntax<'a> {
        let decl = self.rewritten_decl(item.item());
        with_children(*item, &[(CodeBlockItemSyntax::ITEM, Some(decl))])
    }

    fn rewritten_decl(&self, decl: Syntax<'a>) -> Syntax<'a> {
        if let Some(if_config) = decl.as_::<IfConfigDeclSyntax<'a>>() {
            return self.rewritten_if_config_decl(if_config);
        }
        modifiers_index(decl.kind()).map_or(decl, |index| self.rewritten_modifiers(decl, index))
    }

    fn rewritten_if_config_decl(&self, decl: IfConfigDeclSyntax<'a>) -> Syntax<'a> {
        let clauses = decl.clauses();
        let new_clauses: Vec<_> = clauses
            .iter()
            .map(|clause| Some(self.rewritten_if_config_clause(clause).raw()))
            .collect();
        let new_clauses = with_layout(*clauses, &new_clauses);
        with_children(*decl, &[(IfConfigDeclSyntax::CLAUSES, Some(new_clauses))])
    }

    fn rewritten_if_config_clause(&self, clause: IfConfigClauseSyntax<'a>) -> Syntax<'a> {
        let Some(statements) = clause
            .elements()
            .and_then(|elements| elements.as_::<CodeBlockItemListSyntax<'a>>())
        else {
            return *clause;
        };
        let new_statements = self.rewritten_code_block_items(statements);
        with_children(
            *clause,
            &[(IfConfigClauseSyntax::ELEMENTS, Some(new_statements))],
        )
    }

    fn rewritten_modifiers(&self, decl: Syntax<'a>, index: usize) -> Syntax<'a> {
        let (invalid_access, valid_access) =
            match self.context.config.file_scoped_declaration_privacy {
                FileScopedAccessLevel::Private => (Keyword::Fileprivate, Keyword::Private),
                FileScopedAccessLevel::Fileprivate => (Keyword::Private, Keyword::Fileprivate),
            };
        let Some(modifiers) = decl
            .child_as::<DeclModifierListSyntax<'a>>(index)
            .filter(|modifiers| contains_modifier(*modifiers, &[invalid_access]))
        else {
            return decl;
        };
        let new_modifiers: Vec<_> = modifiers
            .iter()
            .map(|modifier| {
                Some(if modifier.name().is_keyword(invalid_access) {
                    self.with_access(modifier, valid_access)
                } else {
                    modifier.raw()
                })
            })
            .collect();
        decl.with(index, Some(with_layout(*modifiers, &new_modifiers)))
    }

    fn with_access(&self, modifier: DeclModifierSyntax<'a>, access: Keyword) -> Raw<'a> {
        let name = modifier.name();
        let new_name =
            self.context
                .arena
                .keyword(access, name.leading_trivia(), name.trailing_trivia());
        modifier
            .with(DeclModifierSyntax::NAME, Some(*new_name))
            .raw()
    }
}

const fn modifiers_index(kind: SyntaxKind) -> Option<usize> {
    match kind {
        SyntaxKind::FunctionDecl => Some(FunctionDeclSyntax::MODIFIERS),
        SyntaxKind::VariableDecl => Some(VariableDeclSyntax::MODIFIERS),
        SyntaxKind::ClassDecl => Some(ClassDeclSyntax::MODIFIERS),
        SyntaxKind::StructDecl => Some(StructDeclSyntax::MODIFIERS),
        SyntaxKind::EnumDecl => Some(EnumDeclSyntax::MODIFIERS),
        SyntaxKind::ProtocolDecl => Some(ProtocolDeclSyntax::MODIFIERS),
        SyntaxKind::TypeAliasDecl => Some(TypeAliasDeclSyntax::MODIFIERS),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::FileScopedDeclarationPrivacy;
    use crate::format::config::{Configuration, FileScopedAccessLevel};
    use crate::format::rules::FormatRule;
    use crate::format::rules::testing::assert_formatting_with;

    const CHANGING: [(&str, FileScopedAccessLevel, &str); 4] = [
        ("private", FileScopedAccessLevel::Fileprivate, "fileprivate"),
        ("private", FileScopedAccessLevel::Private, "private"),
        (
            "fileprivate",
            FileScopedAccessLevel::Fileprivate,
            "fileprivate",
        ),
        ("fileprivate", FileScopedAccessLevel::Private, "private"),
    ];

    const UNCHANGING: [(&str, FileScopedAccessLevel, &str); 4] = [
        ("private", FileScopedAccessLevel::Fileprivate, "private"),
        ("private", FileScopedAccessLevel::Private, "private"),
        (
            "fileprivate",
            FileScopedAccessLevel::Fileprivate,
            "fileprivate",
        ),
        ("fileprivate", FileScopedAccessLevel::Private, "fileprivate"),
    ];

    fn run_with_multiple_configurations(
        source: &str,
        test_configurations: [(&str, FileScopedAccessLevel, &str); 4],
    ) {
        for (original, desired, expected) in test_configurations {
            let configuration = Configuration {
                file_scoped_declaration_privacy: desired,
                ..Configuration::default()
            };
            assert_formatting_with(
                &configuration,
                FileScopedDeclarationPrivacy::NAME,
                &source.replace("$access$", original),
                &source.replace("$access$", expected),
            );
        }
    }

    #[test]
    fn file_scope_decls() {
        run_with_multiple_configurations(
            r#"
        $access$ class Foo {}
        $access$ struct Foo {}
        $access$ enum Foo {}
        $access$ protocol Foo {}
        $access$ typealias Foo = Bar
        $access$ func foo() {}
        $access$ var foo: Bar
        "#,
            CHANGING,
        );
    }

    #[test]
    fn file_scope_extensions_are_not_changed() {
        run_with_multiple_configurations(
            r#"
        $access$ extension Foo {}
        "#,
            UNCHANGING,
        );
    }

    #[test]
    fn non_file_scope_decls_are_not_changed() {
        run_with_multiple_configurations(
            r#"
        enum Namespace {
          $access$ class Foo {}
          $access$ struct Foo {}
          $access$ enum Foo {}
          $access$ typealias Foo = Bar
          $access$ func foo() {}
          $access$ var foo: Bar
        }
        "#,
            UNCHANGING,
        );
    }

    #[test]
    fn file_scope_decls_inside_conditionals() {
        run_with_multiple_configurations(
            r#"
        #if FOO
          $access$ class Foo {}
        #elseif BAR
          $access$ class Foo {}
        #else
          $access$ class Foo {}
        #endif
        "#,
            CHANGING,
        );
    }

    #[test]
    fn file_scope_decls_inside_nested_conditionals() {
        run_with_multiple_configurations(
            r#"
        #if FOO
          #if BAR
            $access$ class Foo {}
            $access$ struct Foo {}
            $access$ enum Foo {}
            $access$ protocol Foo {}
            $access$ typealias Foo = Bar
            $access$ func foo() {}
            $access$ var foo: Bar
          #endif
        #endif
        "#,
            CHANGING,
        );
    }

    #[test]
    fn leading_trivia_is_preserved() {
        run_with_multiple_configurations(
            r#"
        /// Some doc comment
        $access$ class Foo {}

        @objc /* comment */ $access$ class Bar {}
        "#,
            CHANGING,
        );
    }

    #[test]
    fn modifier_detail_is_preserved() {
        run_with_multiple_configurations(
            r#"
        public $access$(set) var foo: Int
        "#,
            CHANGING,
        );
    }
}
