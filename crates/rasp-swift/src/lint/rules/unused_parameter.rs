use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::visible_names::Declarations;
use crate::syntax::{
    ClosureExprSyntax, ClosureParameterClauseSyntax, ClosureShorthandParameterListSyntax,
    CodeBlockItemListSyntax, DeclReferenceExprSyntax, FunctionDeclSyntax,
    FunctionParameterClauseSyntax, IdentifierPatternSyntax, InitializerDeclSyntax,
    MemberAccessExprSyntax, OptionalBindingConditionSyntax, SubscriptDeclSyntax, Syntax,
    SyntaxCollection, SyntaxKind, SyntaxVisitor, TokenKind, TokenSyntax, VisitorContinueKind, walk,
};

pub const RULE: Rule = Rule::warning("unused_parameter", check).opt_in();

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let allows_underscores = options.bool("allow_underscore_prefixed_names", false);
    let mut check_all = |parameters: Vec<Parameter<'_>>, body: CodeBlockItemListSyntax<'_>| {
        for parameter in parameters {
            let name = parameter.name.text();
            if name != "_" && !(allows_underscores && name.starts_with('_')) {
                check_parameter(file, parameter, body, report);
            }
        }
    };
    for function in file.nodes::<FunctionDeclSyntax<'_>>() {
        if let Some(body) = function.body() {
            let clause = function.signature().parameter_clause();
            let is_operator = function.name().token_kind() != TokenKind::Identifier;
            check_all(parameters(clause, !is_operator), body.statements());
        }
    }
    for initializer in file.nodes::<InitializerDeclSyntax<'_>>() {
        if let Some(body) = initializer.body() {
            let clause = initializer.signature().parameter_clause();
            check_all(parameters(clause, true), body.statements());
        }
    }
    for subscript in file.nodes::<SubscriptDeclSyntax<'_>>() {
        if let Some(body) = subscript
            .accessor_block()
            .and_then(|block| block.accessors().as_())
        {
            check_all(parameters(subscript.parameter_clause(), false), body);
        }
    }
    for closure in file.nodes::<ClosureExprSyntax<'_>>() {
        check_all(closure_parameters(closure), closure.statements());
    }
}

#[derive(Clone, Copy)]
struct Parameter<'a> {
    first_name: TokenSyntax<'a>,
    name: TokenSyntax<'a>,
    has_label: bool,
    is_wrapped: bool,
}

fn parameters(clause: FunctionParameterClauseSyntax<'_>, has_labels: bool) -> Vec<Parameter<'_>> {
    clause
        .parameters()
        .iter()
        .map(|parameter| Parameter {
            first_name: parameter.first_name(),
            name: parameter.second_name().unwrap_or(parameter.first_name()),
            has_label: has_labels || parameter.second_name().is_some(),
            is_wrapped: !parameter.attributes().is_empty(),
        })
        .collect()
}

fn closure_parameters(closure: ClosureExprSyntax<'_>) -> Vec<Parameter<'_>> {
    let Some(clause) = closure
        .signature()
        .and_then(|signature| signature.parameter_clause())
    else {
        return Vec::new();
    };
    if let Some(names) = clause.as_::<ClosureShorthandParameterListSyntax<'_>>() {
        let names = names.iter().map(|parameter| parameter.name());
        return names
            .map(|name| Parameter {
                first_name: name,
                name,
                has_label: false,
                is_wrapped: is_projected(name),
            })
            .collect();
    }
    clause
        .as_::<ClosureParameterClauseSyntax<'_>>()
        .into_iter()
        .flat_map(|clause| clause.parameters().iter())
        .map(|parameter| Parameter {
            first_name: parameter.first_name(),
            name: parameter.second_name().unwrap_or(parameter.first_name()),
            has_label: parameter.second_name().is_some(),
            is_wrapped: !parameter.attributes().is_empty() || is_projected(parameter.first_name()),
        })
        .collect()
}

fn is_projected(name: TokenSyntax<'_>) -> bool {
    name.text().trim_matches('`').starts_with('$')
}

fn check_parameter(
    file: &File<'_>,
    parameter: Parameter<'_>,
    body: CodeBlockItemListSyntax<'_>,
    report: &mut Report<'_, '_>,
) {
    let mut finder = Finder {
        name: parameter
            .name
            .text()
            .trim_matches('`')
            .trim_start_matches('$'),
        is_wrapped: parameter.is_wrapped,
        declarations: Declarations::default(),
        is_used: false,
    };
    finder.declarations.open_scope([]);
    for item in body.iter() {
        walk(&mut finder, *item);
    }
    if finder.is_used {
        return;
    }
    let name = parameter.name;
    let start = name.start_position();
    let end = name.end_position_before_trailing_trivia();
    let text = name.text();
    report.at(
        start,
        format!("Parameter '{text}' is unused; consider removing or replacing it with '_'"),
    );
    let label = parameter.first_name.start_position();
    if parameter.first_name.text() == "_" && file.comments_between(label, start).is_empty() {
        report.edit(start, label..end, "_");
    } else if label == start && parameter.has_label {
        report.edit(start, end..end, " _");
    } else {
        report.edit(start, start..end, "_");
    }
}

struct Finder<'a> {
    name: &'a str,
    is_wrapped: bool,
    declarations: Declarations<'a>,
    is_used: bool,
}

impl<'a> SyntaxVisitor<'a> for Finder<'a> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        if self.is_used || is_type_declaration(node) {
            return VisitorContinueKind::SkipChildren;
        }
        self.is_used = used_name(node).is_some_and(|name| {
            let name = name.text().trim_matches('`');
            let is_wrapper =
                |prefix| self.is_wrapped && name.strip_prefix(prefix) == Some(self.name);
            (name == self.name || is_wrapper('$') || is_wrapper('_'))
                && !self.declarations.contains(name)
        });
        self.declarations.enter(node);
        VisitorContinueKind::VisitChildren
    }

    fn visit_post(&mut self, node: Syntax<'a>) {
        self.declarations.leave(node);
    }
}

fn is_type_declaration(node: Syntax<'_>) -> bool {
    matches!(
        node.kind(),
        SyntaxKind::ActorDecl
            | SyntaxKind::ClassDecl
            | SyntaxKind::EnumDecl
            | SyntaxKind::StructDecl
    )
}

fn used_name(node: Syntax<'_>) -> Option<TokenSyntax<'_>> {
    if let Some(reference) = node.as_::<DeclReferenceExprSyntax<'_>>() {
        let is_member = node
            .parent()
            .and_then(Syntax::as_::<MemberAccessExprSyntax<'_>>)
            .is_some_and(|member| member.decl_name() == reference);
        return (!is_member).then(|| reference.base_name());
    }
    let binding = node.as_::<OptionalBindingConditionSyntax<'_>>()?;
    let pattern = binding.pattern().as_::<IdentifierPatternSyntax<'_>>()?;
    binding
        .initializer()
        .is_none()
        .then(|| pattern.identifier())
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;
    use crate::lint::testing::fixed;

    #[test]
    fn follows_shadowing_names() {
        assert_marked(
            "unused_parameter",
            "",
            "func f(↓a: Int) { let a = 1; a; a }\nfunc f(a: Int) { let a = a; a }\nfunc f(↓a: Int) { struct B { let c = a } }\nfunc f(a: Int) { if let a { } }",
        );
    }

    #[test]
    fn keeps_the_label_and_comments() {
        assert_eq!(
            fixed(
                "unused_parameter",
                "func f(a: Int, b c: Int, _ /* why */ d: Int) { }"
            ),
            "func f(a _: Int, b _: Int, _ /* why */ _: Int) { }"
        );
    }

    #[test]
    fn replaces_the_name_of_a_closure_parameter() {
        assert_eq!(
            fixed("unused_parameter", "a { b, c in c }"),
            "a { _, c in c }"
        );
    }

    #[test]
    fn allows_underscore_prefixes() {
        assert_marked(
            "unused_parameter",
            "{allow_underscore_prefixed_names: true}",
            "func f(_a: Int, ↓b: Int) { }",
        );
    }

    #[test]
    fn operators_have_no_labels_to_keep() {
        assert_eq!(
            fixed(
                "unused_parameter",
                "struct F { static func == (lhs: F, rhs: F) -> Bool { true } }"
            ),
            "struct F { static func == (_: F, _: F) -> Bool { true } }"
        );
    }

    #[test]
    fn a_property_wrapper_is_used_through_its_other_names() {
        assert_marked(
            "unused_parameter",
            "",
            "func f(@W a: Int) { $a }\nfunc f(@W a: Int) { _a }\nfunc f(@W ↓a: Int) { b }\nfunc f(↓a: Int) { _a }",
        );
        assert_marked(
            "unused_parameter",
            "",
            "f { $a in a }\nf { $a in _a }\nf { $a in $a }\nf { ($a: Binding<B>) in a }\nf { ↓$a in b }\nfunc f(@W ↓a: Int) { let _a = 1; _a }",
        );
    }
}
