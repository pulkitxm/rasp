use super::{Report, is_inside};
use crate::format::convenience::contains_modifier;
use crate::format::doc_comment::DocumentationCommentText;
use crate::lint::file::File;
use crate::syntax::{
    ActorDeclSyntax, ClassDeclSyntax, DeclModifierListSyntax, DeinitializerDeclSyntax,
    EnumDeclSyntax, FunctionDeclSyntax, InitializerDeclSyntax, Keyword, ProtocolDeclSyntax,
    StructDeclSyntax, SubscriptDeclSyntax, Syntax, SyntaxCollection, SyntaxKind, SyntaxNode,
    TriviaPiece, TypeAliasDeclSyntax, VariableDeclSyntax,
};

const CLOSED: [SyntaxKind; 7] = [
    SyntaxKind::DeinitializerDecl,
    SyntaxKind::FunctionDecl,
    SyntaxKind::InitializerDecl,
    SyntaxKind::ProtocolDecl,
    SyntaxKind::SubscriptDecl,
    SyntaxKind::TypeAliasDecl,
    SyntaxKind::VariableDecl,
];

type Declaration<'a> = (Syntax<'a>, DeclModifierListSyntax<'a>, String);

pub fn full_name(function: FunctionDeclSyntax<'_>) -> String {
    let parameters = function.signature().parameter_clause().parameters();
    let labels: String = parameters
        .iter()
        .map(|parameter| format!("{}:", parameter.first_name().text()))
        .collect();
    format!("{}({labels})", function.name().text())
}

macro_rules! named {
    ($file:expr, $($kind:ident),+) => {
        std::iter::empty()$(.chain($file.nodes::<$kind<'_>>().map(|node| {
            (node.syntax(), node.modifiers(), node.name().text().to_owned())
        })))+
    };
}

macro_rules! called {
    ($file:expr, $($kind:ident $name:literal),+) => {
        std::iter::empty()$(.chain($file.nodes::<$kind<'_>>().map(|node| {
            (node.syntax(), node.modifiers(), $name.to_owned())
        })))+
    };
}

fn declarations<'a>(file: &File<'a>) -> Vec<Declaration<'a>> {
    let functions = file
        .nodes::<FunctionDeclSyntax<'_>>()
        .map(|node| (node.syntax(), node.modifiers(), full_name(node)));
    let variables = file.nodes::<VariableDeclSyntax<'_>>().filter_map(|node| {
        let binding = node.bindings().only()?;
        let name = binding.pattern().trimmed_description();
        Some((node.syntax(), node.modifiers(), name))
    });
    named!(
        file,
        ActorDeclSyntax,
        ClassDeclSyntax,
        EnumDeclSyntax,
        ProtocolDeclSyntax,
        StructDeclSyntax,
        TypeAliasDeclSyntax
    )
    .chain(called!(
        file,
        DeinitializerDeclSyntax "deinit",
        InitializerDeclSyntax "init",
        SubscriptDeclSyntax "subscript"
    ))
    .chain(functions)
    .chain(variables)
    .collect()
}

pub fn all_public_declarations_have_documentation(file: &File<'_>, report: &mut Report) {
    for (node, modifiers, name) in declarations(file) {
        if contains_modifier(modifiers, &[Keyword::Public])
            && !contains_modifier(modifiers, &[Keyword::Override])
            && DocumentationCommentText::extracted_from(node.leading_trivia()).is_none()
            && !is_inside(node, &CLOSED)
        {
            let message = format!("add a documentation comment for '{name}'");
            report.at(node.start_position(), message);
        }
    }
}

pub fn no_block_comments(file: &File<'_>, report: &mut Report) {
    for comment in &file.comments {
        if !matches!(comment.piece, TriviaPiece::BlockComment(_)) {
            continue;
        }
        let token = file
            .tokens
            .partition_point(|token| token.end_position() <= comment.start);
        if let Some(token) = file.tokens.get(token) {
            report.beside(
                token.start_position(),
                comment.start,
                "replace this block comment with line comments",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::format::lint::testing::assert_found;

    #[test]
    fn a_public_declaration_needs_a_documentation_comment() {
        let source = "public struct Wall {\n  public var width: Int\n  /// Paints it.\n  public func paint() {}\n  public func wash(with soap: Int, _ b: Int) {}\n  // Not enough.\n  public init() { public struct A {} }\n  func dry() {}\n  public override func a() {}\n}\n";
        assert_found(
            "AllPublicDeclarationsHaveDocumentation",
            source,
            &[
                (1, 1, "add a documentation comment for 'Wall'"),
                (2, 3, "add a documentation comment for 'width'"),
                (5, 3, "add a documentation comment for 'wash(with:_:)'"),
                (7, 3, "add a documentation comment for 'init'"),
            ],
        );
    }

    #[test]
    fn a_member_of_a_public_protocol_needs_none() {
        let source = "/// Paints.\npublic protocol Painter { func paint() }\npublic extension Wall { public typealias A = Int }\n";
        assert_found(
            "AllPublicDeclarationsHaveDocumentation",
            source,
            &[(3, 25, "add a documentation comment for 'A'")],
        );
    }

    #[test]
    fn block_comments_are_found_everywhere() {
        let source = "/* a */ let b /* c */ = 1 // d\n/** e */\nlet f = 2\n";
        let message = "replace this block comment with line comments";
        assert_found(
            "NoBlockComments",
            source,
            &[(1, 1, message), (1, 15, message)],
        );
    }

    #[test]
    fn a_comment_switches_single_rules_off() {
        let source = "// swift-format-ignore: NoBlockComments\nlet a = 1 /* b */\nlet c = 1 /* d */\n// swift-format-ignore\nlet e = 1 /* f */\n";
        let message = "replace this block comment with line comments";
        assert_found("NoBlockComments", source, &[(3, 11, message)]);
        let source = "let a = 1\n/* b */\n// swift-format-ignore\n/* c */\nlet d = 1\n/* e */\n";
        assert_found("NoBlockComments", source, &[(6, 1, message)]);
        let source = "// swift-format-ignore-file\nlet a = 1 /* b */\n";
        assert_found("NoBlockComments", source, &[]);
    }
}
