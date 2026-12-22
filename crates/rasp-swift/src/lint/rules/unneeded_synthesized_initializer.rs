use super::Rule;
use crate::lint::attributes::has_modifier;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AssignmentExprSyntax, CodeBlockItemSyntax, CodeBlockSyntax, DeclModifierListSyntax,
    DeclReferenceExprSyntax, FunctionParameterListSyntax, FunctionParameterSyntax,
    IdentifierPatternSyntax, InitializerDeclSyntax, Keyword, MemberAccessExprSyntax,
    PatternBindingSyntax, SequenceExprSyntax, StructDeclSyntax, Syntax, SyntaxCollection,
    SyntaxKind, SyntaxNode, SyntaxVisitor, TokenKind, TypeSyntax, VariableDeclSyntax,
    VisitorContinueKind, walk,
};

pub const RULE: Rule = Rule::warning("unneeded_synthesized_initializer", check);

const DEFAULT: &str =
    "This default initializer would be synthesized automatically - you do not need to define it";
const MEMBERWISE: &str =
    "This memberwise initializer would be synthesized automatically - you do not need to define it";

#[derive(Default)]
struct Structs<'a> {
    found: Vec<StructDeclSyntax<'a>>,
}

impl<'a> SyntaxVisitor<'a> for Structs<'a> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        match node.kind() {
            SyntaxKind::ActorDecl
            | SyntaxKind::EnumDecl
            | SyntaxKind::ExtensionDecl
            | SyntaxKind::FunctionDecl
            | SyntaxKind::InitializerDecl
            | SyntaxKind::ProtocolDecl
            | SyntaxKind::SubscriptDecl
            | SyntaxKind::VariableDecl => return VisitorContinueKind::SkipChildren,
            SyntaxKind::StructDecl => self.found.extend(node.as_::<StructDeclSyntax<'_>>()),
            _ => {}
        }
        VisitorContinueKind::VisitChildren
    }
}

#[derive(Default)]
struct Members<'a> {
    properties: Vec<VariableDeclSyntax<'a>>,
    initializers: Vec<InitializerDeclSyntax<'a>>,
}

impl<'a> SyntaxVisitor<'a> for Members<'a> {
    fn visit(&mut self, node: Syntax<'a>) -> VisitorContinueKind {
        match node.kind() {
            SyntaxKind::VariableDecl => {
                let property = VariableDeclSyntax::cast_unchecked(node);
                if !has_modifier(property.modifiers(), Keyword::Static) {
                    self.properties.push(property);
                }
            }
            SyntaxKind::InitializerDecl => {
                self.initializers
                    .push(InitializerDeclSyntax::cast_unchecked(node));
            }
            SyntaxKind::ActorDecl
            | SyntaxKind::ClassDecl
            | SyntaxKind::EnumDecl
            | SyntaxKind::ExtensionDecl
            | SyntaxKind::FunctionDecl
            | SyntaxKind::ProtocolDecl
            | SyntaxKind::StructDecl => {}
            _ => return VisitorContinueKind::VisitChildren,
        }
        VisitorContinueKind::SkipChildren
    }
}

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let mut structs = Structs::default();
    walk(&mut structs, *file.root);
    for node in structs.found {
        let mut members = Members::default();
        walk(&mut members, *node.member_block());
        if !members
            .initializers
            .iter()
            .all(|initializer| is_synthesized(*initializer, &members.properties))
        {
            continue;
        }
        for initializer in members.initializers {
            let is_default = initializer
                .signature()
                .parameter_clause()
                .parameters()
                .is_empty();
            let position = initializer.start_position();
            report.at(position, if is_default { DEFAULT } else { MEMBERWISE });
            let range = initializer.position()..initializer.end_position();
            let has_semicolon = initializer
                .next_token()
                .is_some_and(|token| token.token_kind() == TokenKind::Semicolon);
            if !has_semicolon && file.comments_between(range.start, range.end).is_empty() {
                report.edit(position, range, "");
            }
        }
    }
}

fn is_synthesized<'a>(
    initializer: InitializerDeclSyntax<'a>,
    properties: &[VariableDeclSyntax<'a>],
) -> bool {
    let parameters = initializer.signature().parameter_clause().parameters();
    let throws = initializer
        .signature()
        .effect_specifiers()
        .is_some_and(|specifiers| specifiers.throws_clause().is_some());
    let does_the_same = if parameters.is_empty() {
        properties
            .iter()
            .all(|property| is_variable_with_value(*property))
            && initializer
                .body()
                .is_none_or(|body| body.statements().is_empty())
    } else {
        matches_properties(parameters, properties)
            && assigns_properties(initializer.body(), properties)
    };
    does_the_same
        && !throws
        && initializer.optional_mark().is_none()
        && initializer.attributes().is_empty()
        && access_level(initializer.modifiers()) == synthesized_access_level(properties)
}

fn first_binding(property: VariableDeclSyntax<'_>) -> Option<PatternBindingSyntax<'_>> {
    property.bindings().first()
}

fn name_of(property: VariableDeclSyntax<'_>) -> Option<&str> {
    let pattern = first_binding(property)?.pattern();
    Some(
        pattern
            .as_::<IdentifierPatternSyntax<'_>>()?
            .identifier()
            .text(),
    )
}

fn is_variable_with_value(property: VariableDeclSyntax<'_>) -> bool {
    property.binding_specifier().is_keyword(Keyword::Var)
        && first_binding(property).is_some_and(|binding| binding.initializer().is_some())
}

fn matches_properties<'a>(
    parameters: FunctionParameterListSyntax<'a>,
    properties: &[VariableDeclSyntax<'a>],
) -> bool {
    parameters.len() == properties.len()
        && parameters
            .iter()
            .zip(properties)
            .all(|(parameter, property)| matches_property(parameter, *property))
}

fn matches_property<'a>(
    parameter: FunctionParameterSyntax<'a>,
    property: VariableDeclSyntax<'a>,
) -> bool {
    let Some(binding) = first_binding(property) else {
        return false;
    };
    let value = binding
        .initializer()
        .filter(|_| property.binding_specifier().is_keyword(Keyword::Var))
        .map(|initializer| initializer.value().description());
    let default_value = parameter
        .default_value()
        .map(|initializer| initializer.value().description());
    parameter.second_name().is_none()
        && parameter.attributes().is_empty()
        && Some(parameter.first_name().text()) == name_of(property)
        && binding
            .type_annotation()
            .is_none_or(|annotation| type_text(annotation.type_()) == type_text(parameter.type_()))
        && value == default_value
}

fn type_text(type_: TypeSyntax<'_>) -> String {
    type_.description().trim_matches([' ', '\t']).to_owned()
}

fn assigns_properties<'a>(
    body: Option<CodeBlockSyntax<'a>>,
    properties: &[VariableDeclSyntax<'a>],
) -> bool {
    let Some(body) = body else {
        return false;
    };
    let assigned: Option<Vec<&str>> = body.statements().iter().map(assigned_property).collect();
    let mut names: Vec<&str> = properties
        .iter()
        .filter_map(|property| name_of(*property))
        .collect();
    assigned.is_some_and(|mut assigned| {
        assigned.sort_unstable();
        names.sort_unstable();
        assigned == names
    })
}

fn assigned_property(statement: CodeBlockItemSyntax<'_>) -> Option<&str> {
    let sequence = statement.item().as_::<SequenceExprSyntax<'_>>()?;
    let mut member = "";
    let mut parameter = "";
    for element in sequence.elements().iter() {
        if let Some(access) = element.as_::<MemberAccessExprSyntax<'_>>() {
            let base = access.base()?.as_::<DeclReferenceExprSyntax<'_>>()?;
            if !base.base_name().is_keyword(Keyword::SelfKw) {
                return None;
            }
            member = access.decl_name().base_name().text();
        } else if let Some(reference) = element.as_::<DeclReferenceExprSyntax<'_>>() {
            parameter = reference.base_name().text();
        } else if !element.is::<AssignmentExprSyntax<'_>>() {
            return None;
        }
    }
    (member == parameter).then_some(member)
}

fn access_level(modifiers: DeclModifierListSyntax<'_>) -> Keyword {
    modifiers
        .iter()
        .filter(|modifier| modifier.detail().is_none())
        .filter_map(|modifier| modifier.name().keyword())
        .find(|keyword| {
            matches!(
                keyword,
                Keyword::Private
                    | Keyword::Fileprivate
                    | Keyword::Package
                    | Keyword::Public
                    | Keyword::Open
            )
        })
        .unwrap_or(Keyword::Internal)
}

fn synthesized_access_level(properties: &[VariableDeclSyntax<'_>]) -> Keyword {
    let levels: Vec<_> = properties
        .iter()
        .map(|property| access_level(property.modifiers()))
        .collect();
    [Keyword::Private, Keyword::Fileprivate]
        .into_iter()
        .find(|level| levels.contains(level))
        .unwrap_or(Keyword::Internal)
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    const RULE: &str = "unneeded_synthesized_initializer";

    #[test]
    fn keeps_an_initializer_with_comments() {
        let source = "struct A {\n  let a: Int\n  /// Doc\n  init(a: Int) { self.a = a }\n}";
        assert_eq!(positions(RULE, "", source), [(4, Some(3))]);
        assert_eq!(fixed(RULE, "", source), source);
    }

    #[test]
    fn leaves_no_lonely_semicolon() {
        let source = "struct A { init() {}; func f() {} }";
        assert_eq!(positions(RULE, "", source), [(1, Some(12))]);
        assert_eq!(fixed(RULE, "", source), source);
    }

    #[test]
    fn accepts_assignments_in_any_order() {
        let source = "struct A {\n  let a: Int\n  let b: Int\n  init(a: Int, b: Int) {\n    self.b = b\n    self.a = a\n  }\n}";
        assert_eq!(
            fixed(RULE, "", source),
            "struct A {\n  let a: Int\n  let b: Int\n}"
        );
    }

    #[test]
    fn needs_every_initializer_to_be_superfluous() {
        let source =
            "struct A {\n  let a: Int\n  init(a: Int) { self.a = a }\n  init(b: Int) { a = b }\n}";
        assert!(positions(RULE, "", source).is_empty());
    }
}
