use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AccessorBlockSyntax, AccessorDeclListSyntax, AccessorDeclSyntax, DeclModifierListSyntax,
    DeclReferenceExprSyntax, Keyword, ProtocolDeclSyntax, SubscriptDeclSyntax, Syntax,
    SyntaxCollection, VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("unused_setter_value", check);

const REASON: &str = "Setter value is not used";
const DEFAULT_NAME: &str = "newValue";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for block in file.nodes::<AccessorBlockSyntax<'_>>() {
        let Some(setter) = setter(block) else {
            continue;
        };
        let name = setter
            .parameters()
            .map_or(DEFAULT_NAME, |parameters| parameters.name().text());
        if !refers_to(*setter, name)
            && !(is_empty(setter) && is_in_override(block))
            && !is_in_protocol(block)
        {
            report.at(setter.start_position(), REASON);
        }
    }
}

fn setter(block: AccessorBlockSyntax<'_>) -> Option<AccessorDeclSyntax<'_>> {
    block
        .accessors()
        .as_::<AccessorDeclListSyntax<'_>>()?
        .iter()
        .find(|accessor| accessor.accessor_specifier().is_keyword(Keyword::Set))
}

fn refers_to(node: Syntax<'_>, name: &str) -> bool {
    node.as_::<DeclReferenceExprSyntax<'_>>()
        .is_some_and(|reference| reference.base_name().text() == name)
        || node.children().any(|child| refers_to(child, name))
}

fn is_empty(setter: AccessorDeclSyntax<'_>) -> bool {
    setter
        .body()
        .is_some_and(|body| body.statements().is_empty())
}

fn is_in_override(block: AccessorBlockSyntax<'_>) -> bool {
    block
        .ancestors()
        .find_map(modifiers)
        .is_some_and(|modifiers| {
            modifiers
                .iter()
                .any(|modifier| modifier.name().is_keyword(Keyword::Override))
        })
}

fn modifiers(node: Syntax<'_>) -> Option<DeclModifierListSyntax<'_>> {
    node.as_::<VariableDeclSyntax<'_>>()
        .map(VariableDeclSyntax::modifiers)
        .or_else(|| Some(node.as_::<SubscriptDeclSyntax<'_>>()?.modifiers()))
}

fn is_in_protocol(block: AccessorBlockSyntax<'_>) -> bool {
    block
        .ancestors()
        .any(|ancestor| ancestor.is::<ProtocolDeclSyntax<'_>>())
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "unused_setter_value";

    #[test]
    fn the_parameter_names_the_value() {
        assert_marked(RULE, "", "var a: Int { get { 1 } ↓set(b) { newValue } }");
        assert_marked(RULE, "", "var a: Int { get { 1 } set(b) { c.b } }");
    }

    #[test]
    fn labels_and_types_do_not_use_the_value() {
        assert_marked(
            RULE,
            "",
            "var a: Int { ↓set { b(newValue: 1 as newValue) } }",
        );
    }

    #[test]
    fn overrides_can_ignore_writes_with_an_empty_setter() {
        assert_marked(RULE, "", "override subscript(a: Int) -> Int { set {} }");
        assert_marked(RULE, "", "override var a: Int { ↓set { b } }");
    }

    #[test]
    fn protocols_have_no_setter_bodies() {
        assert_marked(RULE, "", "protocol A { var a: Int { get set } }");
    }
}
