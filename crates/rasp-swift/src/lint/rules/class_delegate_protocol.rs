use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AttributeSyntax, ClassRestrictionTypeSyntax, CompositionTypeSyntax,
    ConformanceRequirementSyntax, GenericRequirementSyntax, IdentifierTypeSyntax,
    ProtocolDeclSyntax, SyntaxCollection, TypeSyntax,
};

pub const RULE: Rule = Rule::warning("class_delegate_protocol", check);

const REASON: &str = "Delegate protocols should be class-only so they can be weakly referenced";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for protocol in file.nodes::<ProtocolDeclSyntax<'_>>() {
        if protocol.name().text().ends_with("Delegate")
            && !is_visible_to_objc(protocol)
            && !inherits_from_class(protocol)
            && !requires_class(protocol)
        {
            report.at(protocol.protocol_keyword().start_position(), REASON);
        }
    }
}

fn is_visible_to_objc(protocol: ProtocolDeclSyntax<'_>) -> bool {
    protocol
        .attributes()
        .iter()
        .filter_map(|attribute| attribute.as_::<AttributeSyntax<'_>>())
        .any(|attribute| type_name(attribute.attribute_name()) == Some("objc"))
}

fn inherits_from_class(protocol: ProtocolDeclSyntax<'_>) -> bool {
    protocol.inheritance_clause().is_some_and(|clause| {
        clause.inherited_types().iter().any(|inherited| {
            let inherited = inherited.type_();
            inherited.is::<ClassRestrictionTypeSyntax<'_>>() || is_class_bound(inherited)
        })
    })
}

fn requires_class(protocol: ProtocolDeclSyntax<'_>) -> bool {
    protocol
        .generic_where_clause()
        .is_some_and(|clause| clause.requirements().iter().any(binds_self_to_class))
}

fn binds_self_to_class(requirement: GenericRequirementSyntax<'_>) -> bool {
    requirement
        .requirement()
        .as_::<ConformanceRequirementSyntax<'_>>()
        .is_some_and(|conformance| {
            type_name(conformance.left_type()) == Some("Self")
                && is_class_bound(conformance.right_type())
        })
}

fn is_class_bound(bound: TypeSyntax<'_>) -> bool {
    if let Some(composition) = bound.as_::<CompositionTypeSyntax<'_>>() {
        return composition
            .elements()
            .iter()
            .any(|element| is_class_bound(element.type_()));
    }
    type_name(bound).is_some_and(|name| {
        matches!(name, "AnyObject" | "NSObjectProtocol" | "Actor") || name.ends_with("Delegate")
    })
}

fn type_name(named: TypeSyntax<'_>) -> Option<&str> {
    Some(named.as_::<IdentifierTypeSyntax<'_>>()?.name().text())
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    const RULE: &str = "class_delegate_protocol";

    #[test]
    fn the_finding_is_the_keyword() {
        assert_marked(RULE, "", "@a public ↓protocol ADelegate: B {}");
    }

    #[test]
    fn restrictions_can_be_anywhere_in_the_clauses() {
        assert_marked(RULE, "", "protocol ADelegate: B, class {}");
        assert_marked(
            RULE,
            "",
            "protocol ADelegate where B == C, Self: D & Actor {}",
        );
        assert_marked(RULE, "", "↓protocol ADelegate where Self.B: AnyObject {}");
    }

    #[test]
    fn nested_protocols_are_found() {
        assert_marked(RULE, "", "enum A { ↓protocol BDelegate {} }");
    }
}
