use crate::syntax::{
    AttributeListSyntax, AttributeSyntax, DeclModifierListSyntax, IdentifierTypeSyntax, Keyword,
    SyntaxCollection,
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
    list.iter().any(|modifier| {
        modifier.detail().is_none()
            && matches!(
                modifier.name().keyword(),
                Some(Keyword::Private | Keyword::Fileprivate)
            )
    })
}
