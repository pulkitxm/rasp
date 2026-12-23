use super::attributes::{attribute_name, attributes};
use super::file::File;
use crate::syntax::{
    ActorDeclSyntax, AttributeListSyntax, AvailabilityArgumentListSyntax, ClassDeclSyntax,
    CodeBlockItemListSyntax, CodeBlockItemSyntax, DeclModifierListSyntax, DeclModifierSyntax,
    DeclSyntax, EnumDeclSyntax, ExtensionDeclSyntax, FunctionDeclSyntax, GenericParameterSyntax,
    IdentifierTypeSyntax, IfConfigDeclSyntax, InheritanceClauseSyntax, Keyword,
    MemberBlockItemListSyntax, MemberBlockSyntax, ProtocolDeclSyntax, StructDeclSyntax, Syntax,
    SyntaxCollection, SyntaxKind, SyntaxNode, SyntaxNodeOfKind, TokenSyntax,
};

#[derive(Clone, Copy)]
pub struct TypeDeclaration<'a> {
    pub node: Syntax<'a>,
    pub attributes: AttributeListSyntax<'a>,
    pub modifiers: DeclModifierListSyntax<'a>,
    pub keyword: TokenSyntax<'a>,
    pub name: Syntax<'a>,
    pub inheritance: Option<InheritanceClauseSyntax<'a>>,
    pub members: MemberBlockItemListSyntax<'a>,
}

impl<'a> TypeDeclaration<'a> {
    pub fn new(node: Syntax<'a>) -> Option<Self> {
        let (inheritance, block) = match node.kind() {
            SyntaxKind::ActorDecl
            | SyntaxKind::ClassDecl
            | SyntaxKind::EnumDecl
            | SyntaxKind::ProtocolDecl
            | SyntaxKind::StructDecl => (5, 7),
            SyntaxKind::ExtensionDecl => (4, 6),
            _ => return None,
        };
        Some(Self {
            node,
            attributes: node.child_as(0)?,
            modifiers: node.child_as(1)?,
            keyword: node.child_as(2)?,
            name: node.child(3)?,
            inheritance: node.child_as(inheritance),
            members: node.child_as::<MemberBlockSyntax<'_>>(block)?.members(),
        })
    }

    pub fn inherits_from(self, name: &str) -> bool {
        inherited_names(self.inheritance).any(|inherited| inherited == name)
    }
}

pub fn type_declarations<'a>(file: &File<'a>) -> impl Iterator<Item = TypeDeclaration<'a>> {
    nodes::<ActorDeclSyntax<'_>>(file)
        .chain(nodes::<ClassDeclSyntax<'_>>(file))
        .chain(nodes::<EnumDeclSyntax<'_>>(file))
        .chain(nodes::<ExtensionDeclSyntax<'_>>(file))
        .chain(nodes::<ProtocolDeclSyntax<'_>>(file))
        .chain(nodes::<StructDeclSyntax<'_>>(file))
        .filter_map(TypeDeclaration::new)
}

const DECLARING_KEYWORDS: [&str; 7] = [
    "actor",
    "associatedtype",
    "class",
    "enum",
    "protocol",
    "struct",
    "typealias",
];

pub fn declares_type(file: &File<'_>, is_wanted: impl Fn(&str) -> bool) -> bool {
    let names = file.tokens.iter().skip(1);
    file.tokens.iter().zip(names).any(|(keyword, name)| {
        DECLARING_KEYWORDS.contains(&keyword.text()) && is_wanted(name.text().trim_matches('`'))
    }) || file
        .nodes::<GenericParameterSyntax<'_>>()
        .any(|parameter| is_wanted(parameter.name().text().trim_matches('`')))
}

pub fn declares_function(file: &File<'_>, name: &str) -> bool {
    file.nodes::<FunctionDeclSyntax<'_>>()
        .any(|function| function.name().text() == name)
}

pub fn enclosing_type(node: Syntax<'_>) -> Option<TypeDeclaration<'_>> {
    node.ancestors().find_map(TypeDeclaration::new)
}

pub fn is_in_protocol(node: Syntax<'_>) -> bool {
    node.ancestors()
        .any(|ancestor| ancestor.kind() == SyntaxKind::ProtocolDecl)
}

pub fn is_declaration(node: Syntax<'_>) -> bool {
    TypeDeclaration::new(node).is_some()
        || matches!(
            node.kind(),
            SyntaxKind::DeinitializerDecl
                | SyntaxKind::FunctionDecl
                | SyntaxKind::InitializerDecl
                | SyntaxKind::SubscriptDecl
                | SyntaxKind::VariableDecl
        )
}

pub fn qualified_name<'a>(file: &File<'a>, node: Syntax<'a>, name: &'a str) -> String {
    let mut parts: Vec<_> = node
        .ancestors()
        .filter_map(TypeDeclaration::new)
        .map(|declaration| file.text(declaration.name))
        .collect();
    parts.reverse();
    parts.push(name);
    parts.join(".")
}

fn nodes<'a, T: SyntaxNodeOfKind<'a>>(file: &File<'a>) -> impl Iterator<Item = Syntax<'a>> {
    file.nodes::<T>().map(SyntaxNode::syntax)
}

pub fn inherited_names(clause: Option<InheritanceClauseSyntax<'_>>) -> impl Iterator<Item = &str> {
    clause
        .into_iter()
        .flat_map(|clause| clause.inherited_types().iter())
        .filter_map(|inherited| {
            let name = inherited.type_().as_::<IdentifierTypeSyntax<'_>>()?;
            Some(name.name().text())
        })
}

pub fn direct_members<'a>(
    list: MemberBlockItemListSyntax<'a>,
) -> impl Iterator<Item = DeclSyntax<'a>> {
    list.iter().map(|item| item.decl())
}

pub fn members_with_conditional<'a>(list: MemberBlockItemListSyntax<'a>) -> Vec<DeclSyntax<'a>> {
    let mut found = Vec::new();
    push_members(list, &mut found);
    found
}

fn push_members<'a>(list: MemberBlockItemListSyntax<'a>, found: &mut Vec<DeclSyntax<'a>>) {
    for member in direct_members(list) {
        let Some(config) = member.as_::<IfConfigDeclSyntax<'_>>() else {
            found.push(member);
            continue;
        };
        for clause in config.clauses().iter() {
            if let Some(list) = clause.elements().and_then(Syntax::as_) {
                push_members(list, found);
            }
        }
    }
}

pub fn statements_with_conditional(list: CodeBlockItemListSyntax<'_>) -> Vec<Syntax<'_>> {
    let mut found = Vec::new();
    push_statements(list, &mut found);
    found
}

fn push_statements<'a>(list: CodeBlockItemListSyntax<'a>, found: &mut Vec<Syntax<'a>>) {
    for statement in list.iter().map(CodeBlockItemSyntax::item) {
        let Some(config) = statement.as_::<IfConfigDeclSyntax<'_>>() else {
            found.push(statement);
            continue;
        };
        for clause in config.clauses().iter() {
            if let Some(list) = clause.elements().and_then(Syntax::as_) {
                push_statements(list, found);
            }
        }
    }
}

pub fn is_type_member(modifiers: DeclModifierListSyntax<'_>) -> bool {
    modifiers.iter().any(is_type_modifier)
}

pub fn is_type_modifier(modifier: DeclModifierSyntax<'_>) -> bool {
    matches!(
        modifier.name().keyword(),
        Some(Keyword::Class | Keyword::Static)
    )
}

pub fn is_unavailable(list: AttributeListSyntax<'_>) -> bool {
    attributes(list)
        .filter(|attribute| attribute_name(*attribute) == Some("available"))
        .filter_map(|attribute| {
            attribute
                .arguments()?
                .as_::<AvailabilityArgumentListSyntax<'_>>()
        })
        .flat_map(|arguments| arguments.iter())
        .any(|argument| {
            argument
                .argument()
                .as_::<TokenSyntax<'_>>()
                .is_some_and(|token| token.is_keyword(Keyword::Unavailable))
        })
}
