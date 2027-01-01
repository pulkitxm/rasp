use super::Report;
use crate::format::convenience::access_level_modifier;
use crate::lint::attributes::has_modifier;
use crate::lint::file::File;
use crate::syntax::{
    AssignmentExprSyntax, CodeBlockSyntax, DeclModifierListSyntax, DeclReferenceExprSyntax,
    FunctionParameterListSyntax, IdentifierPatternSyntax, InfixOperatorExprSyntax,
    InitializerDeclSyntax, Keyword, MemberAccessExprSyntax, StructDeclSyntax, SyntaxCollection,
    VariableDeclSyntax,
};

fn first_name(variable: VariableDeclSyntax<'_>) -> Option<&str> {
    variable
        .bindings()
        .iter()
        .find_map(|binding| binding.pattern().as_::<IdentifierPatternSyntax<'_>>())
        .map(|pattern| pattern.identifier().text())
}

fn matches_properties(
    parameters: FunctionParameterListSyntax<'_>,
    properties: &[VariableDeclSyntax<'_>],
) -> bool {
    parameters.len() == properties.len()
        && parameters
            .iter()
            .zip(properties)
            .all(|(parameter, property)| {
                let Some(binding) = property.bindings().first() else {
                    return false;
                };
                let Some(annotation) = binding.type_annotation() else {
                    return false;
                };
                let is_variable = property.binding_specifier().is_keyword(Keyword::Var);
                let value = binding
                    .initializer()
                    .filter(|_| is_variable)
                    .map(|initializer| initializer.value().description());
                let default = parameter
                    .default_value()
                    .map(|default| default.value().description());
                parameter.second_name().is_none()
                    && value == default
                    && first_name(*property) == Some(parameter.first_name().text())
                    && annotation.type_().description().trim()
                        == parameter.type_().description().trim()
            })
}

fn assigned_name(statement: InfixOperatorExprSyntax<'_>) -> Option<&str> {
    _ = statement.operator().as_::<AssignmentExprSyntax<'_>>()?;
    let member = statement
        .left_operand()
        .as_::<MemberAccessExprSyntax<'_>>()?;
    let value = statement
        .right_operand()
        .as_::<DeclReferenceExprSyntax<'_>>()?;
    let name = member.decl_name().base_name().text();
    let is_own = member.base()?.trimmed_description() == "self";
    (is_own && value.base_name().text() == name).then_some(name)
}

fn assigns_properties(body: CodeBlockSyntax<'_>, properties: &[VariableDeclSyntax<'_>]) -> bool {
    let assigned: Option<Vec<&str>> = body
        .statements()
        .iter()
        .map(|statement| assigned_name(statement.item().as_()?))
        .collect();
    let named: Option<Vec<&str>> = properties.iter().copied().map(first_name).collect();
    assigned
        .zip(named)
        .is_some_and(|(mut assigned, mut named)| {
            assigned.sort_unstable();
            named.sort_unstable();
            assigned == named
        })
}

fn has_synthesized_access(
    modifiers: DeclModifierListSyntax<'_>,
    properties: &[VariableDeclSyntax<'_>],
) -> bool {
    let is_any = |keyword| {
        properties.iter().any(|property| {
            property
                .modifiers()
                .iter()
                .any(|modifier| modifier.name().is_keyword(keyword) && modifier.detail().is_none())
        })
    };
    let expected = [Keyword::Private, Keyword::Fileprivate]
        .into_iter()
        .find(|keyword| is_any(*keyword));
    let written = access_level_modifier(modifiers).and_then(|modifier| modifier.name().keyword());
    written.filter(|keyword| *keyword != Keyword::Internal) == expected
}

pub fn use_synthesized_initializer(file: &File<'_>, report: &mut Report) {
    for structure in file.folded_nodes::<StructDeclSyntax<'_>>() {
        let members = || {
            structure
                .member_block()
                .members()
                .iter()
                .map(|member| member.decl())
        };
        let properties: Vec<VariableDeclSyntax<'_>> = members()
            .filter_map(|member| member.as_::<VariableDeclSyntax<'_>>())
            .filter(|variable| !has_modifier(variable.modifiers(), Keyword::Static))
            .collect();
        let initializers: Vec<InitializerDeclSyntax<'_>> =
            members().filter_map(|member| member.as_()).collect();
        let is_redundant = |initializer: &InitializerDeclSyntax<'_>| {
            let signature = initializer.signature();
            let throws = signature
                .effect_specifiers()
                .and_then(|effects| effects.throws_clause());
            initializer.optional_mark().is_none()
                && throws.is_none()
                && initializer.attributes().is_empty()
                && matches_properties(signature.parameter_clause().parameters(), &properties)
                && initializer
                    .body()
                    .is_some_and(|body| assigns_properties(body, &properties))
                && has_synthesized_access(initializer.modifiers(), &properties)
        };
        if initializers.iter().all(is_redundant) {
            for initializer in initializers {
                report.at(
                    initializer.start_position(),
                    "remove this explicit initializer, which is identical to the compiler-synthesized initializer",
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::format::lint::testing::findings;

    fn is_found(properties: &str, initializers: &str) -> bool {
        let source = format!("struct Wall {{\n{properties}\n{initializers}\n}}\n");
        !findings("UseSynthesizedInitializer", &source).is_empty()
    }

    #[test]
    fn an_initializer_that_the_compiler_writes_is_found() {
        let properties = "  let width: Int\n  var color: String = \"red\"";
        let parameters = "width: Int, color: String = \"red\"";
        let body = "{\n    self.width = width\n    self.color = color\n  }";
        assert!(is_found(
            properties,
            &format!("  init({parameters}) {body}")
        ));
        assert!(is_found(
            properties,
            &format!("  internal init({parameters}) {body}")
        ));
        for other in [
            format!("  public init({parameters}) {body}"),
            format!("  private init({parameters}) {body}"),
            format!("  init?({parameters}) {body}"),
            format!("  init({parameters}) throws {body}"),
            format!("  @inlinable init({parameters}) {body}"),
            format!("  init(width: Int, color: String) {body}"),
            format!("  init(width: Double, color: String = \"red\") {body}"),
            format!("  init({parameters}) {{ self.width = width }}"),
            format!("  init({parameters}) {{ self.width = width; self.color = b }}"),
            format!("  init({parameters}) {body}\n  init() {{ a() }}"),
        ] {
            assert!(!is_found(properties, &other), "{other}");
        }
    }

    #[test]
    fn a_private_property_makes_the_synthesized_initializer_private() {
        let body = "init(width: Int) { self.width = width }";
        assert!(!is_found("  private let width: Int", body));
        assert!(is_found(
            "  private let width: Int",
            &format!("private {body}")
        ));
        assert!(is_found(
            "  fileprivate let width: Int",
            &format!("fileprivate {body}")
        ));
        assert!(is_found("  private(set) var width: Int", body));
        assert!(is_found("  static let a = 1\n  let width: Int", body));
    }
}
