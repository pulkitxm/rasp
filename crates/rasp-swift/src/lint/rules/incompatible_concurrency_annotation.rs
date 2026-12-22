use super::Rule;
use crate::lint::attributes::{attribute_name, attributes, has_attribute, has_modifier};
use crate::lint::declarations::type_declarations;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AttributeListSyntax, AttributedTypeSyntax, ClassDeclSyntax, CompositionTypeSyntax,
    ConformanceRequirementSyntax, DeclModifierListSyntax, EnumDeclSyntax, FunctionDeclSyntax,
    FunctionSignatureSyntax, GenericWhereClauseSyntax, IdentifierTypeSyntax, InitializerDeclSyntax,
    Keyword, StructDeclSyntax, SubscriptDeclSyntax, Syntax, SyntaxCollection, SyntaxKind,
    TriviaPiece, TypeSyntax,
};

pub const RULE: Rule = Rule::warning("incompatible_concurrency_annotation", check).opt_in();

const REASON: &str = "Declaration should be @preconcurrency to maintain compatibility with Swift 5";
const KEYWORD: usize = 2;

struct Declaration<'a> {
    node: Syntax<'a>,
    attributes: AttributeListSyntax<'a>,
    modifiers: DeclModifierListSyntax<'a>,
    signature: [Option<Syntax<'a>>; 2],
    requirements: Option<GenericWhereClauseSyntax<'a>>,
}

impl<'a> Declaration<'a> {
    fn new(node: Syntax<'a>) -> Option<Self> {
        let (signature, requirements) = match node.kind() {
            SyntaxKind::ClassDecl => (
                [None, None],
                node.as_::<ClassDeclSyntax<'_>>()?.generic_where_clause(),
            ),
            SyntaxKind::EnumDecl => (
                [None, None],
                node.as_::<EnumDeclSyntax<'_>>()?.generic_where_clause(),
            ),
            SyntaxKind::StructDecl => (
                [None, None],
                node.as_::<StructDeclSyntax<'_>>()?.generic_where_clause(),
            ),
            SyntaxKind::ProtocolDecl => ([None, None], None),
            SyntaxKind::FunctionDecl => {
                let function = node.as_::<FunctionDeclSyntax<'_>>()?;
                (
                    parts_of(function.signature()),
                    function.generic_where_clause(),
                )
            }
            SyntaxKind::InitializerDecl => {
                let initializer = node.as_::<InitializerDeclSyntax<'_>>()?;
                (
                    parts_of(initializer.signature()),
                    initializer.generic_where_clause(),
                )
            }
            SyntaxKind::SubscriptDecl => {
                let subscript = node.as_::<SubscriptDeclSyntax<'_>>()?;
                let signature = [
                    Some(*subscript.parameter_clause()),
                    Some(*subscript.return_clause()),
                ];
                (signature, subscript.generic_where_clause())
            }
            _ => return None,
        };
        Some(Self {
            node,
            attributes: node.child_as(0)?,
            modifiers: node.child_as(1)?,
            signature,
            requirements,
        })
    }

    fn is_visible(&self) -> bool {
        has_modifier(self.modifiers, Keyword::Public) || has_modifier(self.modifiers, Keyword::Open)
    }

    fn is_incompatible(&self, actors: &[&str]) -> bool {
        let is_isolated = attributes(self.attributes)
            .filter_map(attribute_name)
            .any(|name| actors.contains(&name));
        is_isolated
            || self.requirements.is_some_and(requires_sendable)
            || self
                .signature
                .iter()
                .flatten()
                .any(|part| has_concurrent_type(*part, actors))
    }
}

fn parts_of(signature: FunctionSignatureSyntax<'_>) -> [Option<Syntax<'_>>; 2] {
    [
        Some(*signature.parameter_clause()),
        signature.return_clause().map(|clause| *clause),
    ]
}

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let names = options.strings("global_actors").unwrap_or_default();
    let actors: Vec<_> = names
        .iter()
        .map(|name| &**name)
        .chain(["MainActor"])
        .collect();
    for declaration in declarations(file) {
        if !declaration.is_visible()
            || has_attribute(declaration.attributes, "preconcurrency")
            || !declaration.is_incompatible(&actors)
        {
            continue;
        }
        let Some(keyword) = declaration.node.child(KEYWORD) else {
            continue;
        };
        let position = keyword.start_position();
        report.at(position, REASON);
        let start = declaration.node.start_position();
        let indentation = indentation(declaration.node);
        report.edit(
            position,
            start..start,
            format!("@preconcurrency\n{indentation}"),
        );
    }
}

fn declarations<'a>(file: &File<'a>) -> impl Iterator<Item = Declaration<'a>> {
    let types = type_declarations(file).map(|declaration| declaration.node);
    let functions = file
        .nodes::<FunctionDeclSyntax<'_>>()
        .map(|function| *function);
    let initializers = file
        .nodes::<InitializerDeclSyntax<'_>>()
        .map(|initializer| *initializer);
    let subscripts = file
        .nodes::<SubscriptDeclSyntax<'_>>()
        .map(|subscript| *subscript);
    types
        .chain(functions)
        .chain(initializers)
        .chain(subscripts)
        .filter_map(Declaration::new)
}

fn requires_sendable(clause: GenericWhereClauseSyntax<'_>) -> bool {
    clause
        .requirements()
        .iter()
        .filter_map(|requirement| {
            requirement
                .requirement()
                .as_::<ConformanceRequirementSyntax<'_>>()
        })
        .any(|requirement| is_sendable(requirement.right_type()))
}

fn is_sendable(type_: TypeSyntax<'_>) -> bool {
    if let Some(composition) = type_.as_::<CompositionTypeSyntax<'_>>() {
        return composition
            .elements()
            .iter()
            .any(|element| is_sendable(element.type_()));
    }
    type_
        .as_::<IdentifierTypeSyntax<'_>>()
        .is_some_and(|type_| type_.name().text() == "Sendable")
}

fn has_concurrent_type(node: Syntax<'_>, actors: &[&str]) -> bool {
    let is_concurrent = node.as_::<AttributedTypeSyntax<'_>>().is_some_and(|type_| {
        attributes(type_.attributes())
            .filter_map(attribute_name)
            .any(|name| name == "Sendable" || actors.contains(&name))
    });
    is_concurrent
        || node
            .children()
            .any(|child| has_concurrent_type(child, actors))
}

fn indentation(node: Syntax<'_>) -> String {
    let mut indentation = String::new();
    let trivia = node.leading_trivia();
    for piece in trivia.iter() {
        if matches!(piece, TriviaPiece::Spaces(_) | TriviaPiece::Tabs(_)) {
            piece.write_to(&mut indentation);
        } else {
            indentation.clear();
        }
    }
    indentation
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions, positions_with};

    const RULE: &str = "incompatible_concurrency_annotation";

    #[test]
    fn the_correction_keeps_docs_and_indentation() {
        assert_eq!(
            fixed(
                RULE,
                "class A {\n  /// B\n  @MainActor\n  public init() {}\n}\n"
            ),
            "class A {\n  /// B\n  @preconcurrency\n  @MainActor\n  public init() {}\n}\n"
        );
    }

    #[test]
    fn the_main_actor_is_always_a_global_actor() {
        let source = "@MainActor public class A {}\n@B public class C {}\n";
        assert_eq!(positions(RULE, source), [(1, 19)]);
        let options = "{global_actors: [B]}";
        assert_eq!(positions_with(RULE, options, source), [(1, 19), (2, 11)]);
    }

    #[test]
    fn sendable_must_be_a_requirement_of_a_where_clause() {
        assert!(positions(RULE, "public func a<B: Sendable>(b: B) {}\n").is_empty());
        let source = "public func a<B>(b: B) where B: Sendable {}\n";
        assert_eq!(positions(RULE, source), [(1, 8)]);
    }
}
