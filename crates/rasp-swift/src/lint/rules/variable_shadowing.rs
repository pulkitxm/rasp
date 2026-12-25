use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::visible_names::{Declarations, pattern_names};
use crate::syntax::{
    DeclReferenceExprSyntax, ExprSyntax, ForStmtSyntax, FunctionDeclSyntax,
    IdentifierPatternSyntax, InitializerClauseSyntax, MemberAccessExprSyntax, MemberBlockSyntax,
    OptionalBindingConditionSyntax, PatternSyntax, Syntax, SyntaxCollection, SyntaxKind,
    SyntaxVisitor, TokenSyntax, ValueBindingPatternSyntax, VariableDeclSyntax, VisitorContinueKind,
    walk,
};

pub const RULE: Rule = Rule::warning("variable_shadowing", check).opt_in();

const REASON: &str = "Do not shadow variables declared in outer scopes";

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let mut visitor = Visitor {
        ignores_parameters: options.bool("ignore_parameters", true),
        declarations: Declarations::default(),
        found: Vec::new(),
    };
    walk(&mut visitor, *file.root);
    for position in visitor.found {
        report.at(position, REASON);
    }
}

struct Visitor<'a> {
    ignores_parameters: bool,
    declarations: Declarations<'a>,
    found: Vec<usize>,
}

impl<'a> SyntaxVisitor<'a> for Visitor<'a> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        if let Some(variable) = node.as_::<VariableDeclSyntax<'_>>() {
            if !is_member(node) {
                self.check_variable(variable);
            }
        } else if let Some(binding) = node.as_::<OptionalBindingConditionSyntax<'_>>() {
            if binding.initializer().is_some() {
                self.check_binding(binding.pattern(), binding.initializer());
            }
        } else if let Some(iteration) = node.as_::<ForStmtSyntax<'_>>() {
            let pattern = iteration.pattern();
            let pattern = pattern
                .as_::<ValueBindingPatternSyntax<'_>>()
                .map_or(pattern, |binding| binding.pattern());
            self.check_binding(pattern, None);
        } else if let Some(function) = node.as_::<FunctionDeclSyntax<'_>>()
            && !self.ignores_parameters
        {
            for parameter in function.signature().parameter_clause().parameters().iter() {
                self.check_name(parameter.second_name().unwrap_or(parameter.first_name()));
            }
        }
        if let Some(members) = node.as_::<MemberBlockSyntax<'_>>() {
            self.declarations.open_scope(member_names(members));
        } else {
            self.declarations.enter(node);
        }
        VisitorContinueKind::VisitChildren
    }

    fn visit_post(&mut self, node: Syntax<'a>) {
        if node.kind() == SyntaxKind::MemberBlock {
            self.declarations.close_scope();
        } else {
            self.declarations.leave(node);
        }
    }
}

impl<'a> Visitor<'a> {
    fn check_variable(&mut self, variable: VariableDeclSyntax<'a>) {
        let is_mutable = variable.binding_specifier().text() == "var";
        for binding in variable.bindings().iter() {
            let value = binding.initializer().filter(|_| is_mutable);
            self.check_binding(binding.pattern(), value);
        }
    }

    fn check_binding(
        &mut self,
        pattern: PatternSyntax<'a>,
        initializer: Option<InitializerClauseSyntax<'a>>,
    ) {
        let value = initializer.and_then(|initializer| copied_name(initializer.value()));
        let is_copy = pattern
            .as_::<IdentifierPatternSyntax<'_>>()
            .is_some_and(|name| Some(name.identifier().text()) == value);
        if !is_copy {
            for name in pattern_names(pattern) {
                self.check_name(name);
            }
        }
    }

    fn check_name(&mut self, name: TokenSyntax<'a>) {
        let text = name.text().trim_matches('`');
        if text != "_" && self.declarations.contains(text) {
            self.found.push(name.start_position());
        }
    }
}

fn is_member(variable: Syntax<'_>) -> bool {
    variable
        .parent()
        .is_some_and(|item| item.kind() == SyntaxKind::MemberBlockItem)
}

fn copied_name(value: ExprSyntax<'_>) -> Option<&str> {
    let reference = match value.as_::<MemberAccessExprSyntax<'_>>() {
        Some(member) => {
            let base = member.base()?.as_::<DeclReferenceExprSyntax<'_>>()?;
            if !matches!(base.base_name().text(), "self" | "Self") {
                return None;
            }
            member.decl_name()
        }
        None => value.as_()?,
    };
    let is_plain = reference.module_selector().is_none() && reference.argument_names().is_none();
    is_plain.then(|| reference.base_name().text())
}

fn member_names(members: MemberBlockSyntax<'_>) -> Vec<&str> {
    members
        .members()
        .iter()
        .filter_map(|member| member.decl().as_::<VariableDeclSyntax<'_>>())
        .flat_map(|variable| variable.bindings().iter())
        .filter_map(|binding| binding.pattern().as_::<IdentifierPatternSyntax<'_>>())
        .map(|name| name.identifier().text())
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn allows_a_copy_only_for_variables() {
        assert_marked(
            "variable_shadowing",
            "{ignore_parameters: false}",
            "func f(a: Int) {\n  var a = a\n  let ↓a = a\n}",
        );
    }

    #[test]
    fn ignores_unnamed_parameters() {
        assert_marked(
            "variable_shadowing",
            "{ignore_parameters: false}",
            "func f(_: Int, b: Int) {\n  func g(_: Int, ↓b: Int) { }\n}",
        );
    }
}
