use super::Rule;
use crate::lint::access::{AccessLevel, AccessScopes};
use crate::lint::attributes::has_modifier;
use crate::lint::declarations::TypeDeclaration;
use crate::lint::file::File;
use crate::lint::options::{Options, Severity};
use crate::lint::report::Report;
use crate::syntax::{
    CodeBlockItemListSyntax, CodeBlockItemSyntax, DeclModifierListSyntax, EnumCaseDeclSyntax,
    IfConfigClauseListSyntax, IfConfigDeclSyntax, InitializerDeclSyntax, Keyword,
    SuppressedTypeSyntax, Syntax, SyntaxCollection, SyntaxKind, SyntaxNode, SyntaxVisitor,
    TokenSyntax, TriviaPiece, VisitorContinueKind, walk,
};

pub const RULE: Rule = Rule::warning("missing_docs", check).opt_in();

const MODIFIERS: usize = 1;
const KEYWORD: usize = 2;

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let mut visitor = Visitor {
        report,
        levels: levels(options),
        excludes_extensions: options.flag("excludes_extensions").unwrap_or(true),
        excludes_inherited_types: options.flag("excludes_inherited_types").unwrap_or(true),
        excludes_trivial_init: options.flag("excludes_trivial_init").unwrap_or_default(),
        scopes: AccessScopes::new(
            options
                .flag("evaluate_effective_access_control_level")
                .unwrap_or_default(),
        ),
    };
    walk(&mut visitor, *file.root);
}

fn levels(options: &Options) -> Vec<(AccessLevel, Severity)> {
    configured_levels(options)
        .filter(|levels| !levels.is_empty())
        .unwrap_or_else(|| {
            vec![
                (AccessLevel::Open, Severity::Warning),
                (AccessLevel::Public, Severity::Warning),
            ]
        })
}

fn configured_levels(options: &Options) -> Option<Vec<(AccessLevel, Severity)>> {
    let mut levels: Vec<(AccessLevel, Severity)> = Vec::new();
    for severity in [Severity::Warning, Severity::Error] {
        let names = options.texts_if_valid(severity.name()).unwrap_or_default();
        for name in names {
            let Some(level) = AccessLevel::from_name(&name) else {
                options.reject(severity.name());
                return None;
            };
            if levels.iter().any(|(known, _)| *known == level) {
                return None;
            }
            levels.push((level, severity));
        }
    }
    Some(levels)
}

struct Visitor<'s, 'r, 'f> {
    report: &'s mut Report<'r, 'f>,
    levels: Vec<(AccessLevel, Severity)>,
    excludes_extensions: bool,
    excludes_inherited_types: bool,
    excludes_trivial_init: bool,
    scopes: AccessScopes,
}

impl<'a> SyntaxVisitor<'a> for Visitor<'_, '_, '_> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        if let Some(declaration) = TypeDeclaration::new(node) {
            return self.visit_type(declaration);
        }
        match node.kind() {
            SyntaxKind::AssociatedTypeDecl
            | SyntaxKind::FunctionDecl
            | SyntaxKind::SubscriptDecl
            | SyntaxKind::TypeAliasDecl
            | SyntaxKind::VariableDecl => {
                self.check_declaration(node);
                VisitorContinueKind::SkipChildren
            }
            SyntaxKind::InitializerDecl => {
                if !self.excludes_trivial_init || has_parameters(node) {
                    self.check_declaration(node);
                }
                VisitorContinueKind::SkipChildren
            }
            SyntaxKind::EnumCaseDecl => {
                self.check_case(node);
                VisitorContinueKind::SkipChildren
            }
            SyntaxKind::ClosureExpr | SyntaxKind::CodeBlock => VisitorContinueKind::SkipChildren,
            _ => VisitorContinueKind::VisitChildren,
        }
    }

    fn visit_post(&mut self, node: Syntax<'a>) {
        if TypeDeclaration::new(node).is_some() {
            self.scopes.leave();
        }
    }
}

impl Visitor<'_, '_, '_> {
    fn visit_type(&mut self, declaration: TypeDeclaration<'_>) -> VisitorContinueKind {
        let is_extension = declaration.node.kind() == SyntaxKind::ExtensionDecl;
        let is_excluded = self.excludes_inherited_types && inherits(declaration);
        if !is_excluded && !(is_extension && self.excludes_extensions) {
            self.check_declaration(declaration.node);
        }
        self.scopes.enter(declaration);
        if is_excluded {
            VisitorContinueKind::SkipChildren
        } else {
            VisitorContinueKind::VisitChildren
        }
    }

    fn check_declaration(&mut self, node: Syntax<'_>) {
        let Some(modifiers) = node.child_as::<DeclModifierListSyntax<'_>>(MODIFIERS) else {
            return;
        };
        if has_modifier(modifiers, Keyword::Override) || has_doc_comment(node) {
            return;
        }
        if let Some(keyword) = node.child_as::<TokenSyntax<'_>>(KEYWORD) {
            self.report_missing(keyword, self.scopes.level(modifiers));
        }
    }

    fn check_case(&mut self, node: Syntax<'_>) {
        if let Some(case) = node.as_::<EnumCaseDeclSyntax<'_>>()
            && !has_doc_comment(node)
        {
            self.report_missing(case.case_keyword(), self.scopes.current());
        }
    }

    fn report_missing(&mut self, keyword: TokenSyntax<'_>, level: AccessLevel) {
        let severity = self
            .levels
            .iter()
            .find(|(checked, _)| *checked == level)
            .map(|(_, severity)| *severity);
        if let Some(severity) = severity {
            self.report.at_with(
                keyword.start_position(),
                severity,
                format!("{} declarations should be documented", level.name()),
            );
        }
    }
}

fn inherits(declaration: TypeDeclaration<'_>) -> bool {
    declaration.inheritance.is_some_and(|clause| {
        clause
            .inherited_types()
            .iter()
            .any(|inherited| !inherited.type_().is::<SuppressedTypeSyntax<'_>>())
    })
}

fn has_parameters(node: Syntax<'_>) -> bool {
    node.as_::<InitializerDeclSyntax<'_>>()
        .is_some_and(|initializer| {
            !initializer
                .signature()
                .parameter_clause()
                .parameters()
                .is_empty()
        })
}

fn has_doc_comment(node: Syntax<'_>) -> bool {
    let last = node
        .leading_trivia()
        .iter()
        .rev()
        .find(|piece| piece.comment_text().is_some());
    match last {
        Some(TriviaPiece::DocBlockComment(_) | TriviaPiece::DocLineComment(_)) => true,
        _ => leading_condition(node).is_some_and(|config| has_doc_comment(*config)),
    }
}

fn leading_condition(node: Syntax<'_>) -> Option<IfConfigDeclSyntax<'_>> {
    let item = node.parent()?.as_::<CodeBlockItemSyntax<'_>>()?;
    let list = item.parent()?.as_::<CodeBlockItemListSyntax<'_>>()?;
    let clause = (item.index_in_parent() == 0).then(|| list.parent())??;
    let clauses = clause.parent()?.as_::<IfConfigClauseListSyntax<'_>>()?;
    clauses.parent().and_then(IfConfigDeclSyntax::cast)
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{positions, positions_with};

    const RULE: &str = "missing_docs";

    #[test]
    fn the_last_comment_decides() {
        assert!(positions(RULE, "// a\n/// b\n\npublic func c() {}\n").is_empty());
        assert_eq!(
            positions(RULE, "/// a\n// b\npublic func c() {}\n"),
            [(3, 8)]
        );
    }

    #[test]
    fn a_comment_before_a_condition_documents_the_first_declaration() {
        let source = "/// a\n#if A\npublic func b() {}\npublic func c() {}\n#endif\n";
        assert_eq!(positions(RULE, source), [(4, 8)]);
    }

    #[test]
    fn a_type_in_a_private_type_has_internal_members() {
        let source = "private struct A {\n  var a: Int\n  struct B { var b: Int }\n}\n";
        assert_eq!(
            positions_with(RULE, "{warning: [internal]}", source),
            [(3, 14)]
        );
        let options = "{warning: [internal], evaluate_effective_access_control_level: true}";
        assert!(positions_with(RULE, options, source).is_empty());
    }

    #[test]
    fn the_effective_level_is_limited_by_the_parents() {
        let source = "/// a\ninternal struct A { public func b() {} }\n";
        assert_eq!(positions(RULE, source), [(2, 28)]);
        let options = "{evaluate_effective_access_control_level: true}";
        assert!(positions_with(RULE, options, source).is_empty());
    }

    #[test]
    fn a_level_with_two_severities_invalidates_the_levels() {
        let source = "func a() {}\npublic func b() {}\n";
        let options = "{warning: [internal], error: [internal]}";
        assert_eq!(positions_with(RULE, options, source), [(2, 8)]);
    }
}
