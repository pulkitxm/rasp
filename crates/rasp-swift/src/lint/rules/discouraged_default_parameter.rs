use super::Rule;
use crate::lint::access::{AccessLevel, AccessScopes};
use crate::lint::declarations::TypeDeclaration;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclModifierListSyntax, FunctionDeclSyntax, FunctionParameterClauseSyntax,
    InitializerDeclSyntax, SubscriptDeclSyntax, Syntax, SyntaxCollection, SyntaxVisitor,
    VisitorContinueKind, walk,
};

pub const RULE: Rule = Rule::warning("discouraged_default_parameter", check).opt_in();

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let mut visitor = Visitor {
        disallowed: disallowed_levels(options).unwrap_or_else(|| {
            options.reject("disallowed_access_levels");
            report.severity = RULE.severity;
            DEFAULT_LEVELS.to_vec()
        }),
        report,
        scopes: AccessScopes::new(true),
    };
    walk(&mut visitor, *file.root);
}

const DEFAULT_LEVELS: [AccessLevel; 2] = [AccessLevel::Internal, AccessLevel::Package];

fn disallowed_levels(options: &Options) -> Option<Vec<AccessLevel>> {
    match options.strings("disallowed_access_levels") {
        Some(names) => names
            .iter()
            .map(|name| AccessLevel::from_name(name))
            .collect(),
        None => Some(DEFAULT_LEVELS.to_vec()),
    }
}

struct Visitor<'s, 'r, 'f> {
    report: &'s mut Report<'r, 'f>,
    disallowed: Vec<AccessLevel>,
    scopes: AccessScopes,
}

impl<'a> SyntaxVisitor<'a> for Visitor<'_, '_, '_> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        if let Some(declaration) = TypeDeclaration::new(node) {
            self.scopes.enter(declaration);
            return VisitorContinueKind::VisitChildren;
        }
        let (modifiers, parameters) = if let Some(function) = node.as_::<FunctionDeclSyntax<'_>>() {
            (
                function.modifiers(),
                function.signature().parameter_clause(),
            )
        } else if let Some(initializer) = node.as_::<InitializerDeclSyntax<'_>>() {
            (
                initializer.modifiers(),
                initializer.signature().parameter_clause(),
            )
        } else if let Some(subscript) = node.as_::<SubscriptDeclSyntax<'_>>() {
            (subscript.modifiers(), subscript.parameter_clause())
        } else {
            return VisitorContinueKind::VisitChildren;
        };
        self.check_parameters(modifiers, parameters);
        VisitorContinueKind::SkipChildren
    }

    fn visit_post(&mut self, node: Syntax<'a>) {
        if TypeDeclaration::new(node).is_some() {
            self.scopes.leave();
        }
    }
}

impl Visitor<'_, '_, '_> {
    fn check_parameters(
        &mut self,
        modifiers: DeclModifierListSyntax<'_>,
        clause: FunctionParameterClauseSyntax<'_>,
    ) {
        let level = self.scopes.level(modifiers);
        if !self.disallowed.contains(&level) {
            return;
        }
        for parameter in clause.parameters().iter() {
            if let Some(default) = parameter.default_value() {
                self.report.at(
                    default.start_position(),
                    format!(
                        "Default parameter values should not be used in '{}' functions",
                        level.name()
                    ),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{positions, positions_with};

    const RULE: &str = "discouraged_default_parameter";

    #[test]
    fn the_effective_level_decides() {
        let source = "private struct A { public func b(c: Int = 1) {} }\n";
        assert!(positions(RULE, source).is_empty());
        let options = "{disallowed_access_levels: [private]}";
        assert_eq!(positions_with(RULE, options, source), [(1, 41)]);
    }

    #[test]
    fn functions_in_functions_are_ignored() {
        let source = "private func a() { func b(c: Int = 1) {} }\n";
        assert!(positions(RULE, source).is_empty());
        let source = "let a = { func b(c: Int = 1) {} }\n";
        assert_eq!(positions(RULE, source), [(1, 25)]);
    }
}
