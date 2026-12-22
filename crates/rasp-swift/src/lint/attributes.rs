use crate::syntax::{
    AttributeListSyntax, AttributeSyntax, DeclModifierListSyntax, DeclModifierSyntax,
    IdentifierTypeSyntax, InheritanceClauseSyntax, Keyword, SyntaxCollection,
};

pub fn attributes<'a>(list: AttributeListSyntax<'a>) -> impl Iterator<Item = AttributeSyntax<'a>> {
    list.iter().filter_map(|element| element.as_())
}

pub fn attribute_name<'a>(attribute: AttributeSyntax<'a>) -> Option<&'a str> {
    let name = attribute
        .attribute_name()
        .as_::<IdentifierTypeSyntax<'_>>()?;
    Some(name.name().text())
}

pub fn has_attribute(list: AttributeListSyntax<'_>, name: &str) -> bool {
    attributes(list).any(|attribute| attribute_name(attribute) == Some(name))
}

pub fn has_modifier(list: DeclModifierListSyntax<'_>, keyword: Keyword) -> bool {
    list.iter()
        .any(|modifier| modifier.name().is_keyword(keyword))
}

pub fn has_private_modifier(list: DeclModifierListSyntax<'_>) -> bool {
    mentions_private(list) && !list.iter().any(is_setter_modifier)
}

pub fn mentions_private(list: DeclModifierListSyntax<'_>) -> bool {
    has_modifier(list, Keyword::Private) || has_modifier(list, Keyword::Fileprivate)
}

pub fn is_setter_modifier(modifier: DeclModifierSyntax<'_>) -> bool {
    modifier
        .detail()
        .is_some_and(|detail| detail.detail().text() == "set")
}

pub fn inherits_from(
    clause: Option<InheritanceClauseSyntax<'_>>,
    is_match: impl Fn(&str) -> bool,
) -> bool {
    clause.is_some_and(|clause| {
        clause
            .inherited_types()
            .iter()
            .filter_map(|inherited| inherited.type_().as_::<IdentifierTypeSyntax<'_>>())
            .any(|type_| is_match(type_.name().text()))
    })
}
