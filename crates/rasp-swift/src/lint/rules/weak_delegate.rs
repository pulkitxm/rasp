use super::Rule;
use crate::lint::attributes::{has_attribute, has_modifier};
use crate::lint::declarations::{direct_members, is_in_protocol};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AccessorBlockSyntax, AccessorDeclListSyntax, ClassDeclSyntax, IdentifierPatternSyntax, Keyword,
    PatternBindingSyntax, SyntaxCollection, VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("weak_delegate", check).opt_in();

const ADAPTORS: [&str; 3] = [
    "NSApplicationDelegateAdaptor",
    "UIApplicationDelegateAdaptor",
    "WKExtensionDelegateAdaptor",
];

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for class in file.nodes::<ClassDeclSyntax<'_>>() {
        if is_in_protocol(*class) {
            continue;
        }
        let variables = direct_members(class.member_block().members())
            .filter_map(|member| member.as_::<VariableDeclSyntax<'_>>());
        for variable in variables {
            if is_strong_delegate(variable) {
                report.at(
                    variable.binding_specifier().start_position(),
                    "Delegates should be weak to avoid reference cycles",
                );
            }
        }
    }
}

fn is_strong_delegate(variable: VariableDeclSyntax<'_>) -> bool {
    let is_weak = has_modifier(variable.modifiers(), Keyword::Weak)
        || has_modifier(variable.modifiers(), Keyword::Unowned);
    let is_adapted = ADAPTORS
        .iter()
        .any(|name| has_attribute(variable.attributes(), name));
    !is_weak && !is_adapted && variable.bindings().only().is_some_and(stores_delegate)
}

fn stores_delegate(binding: PatternBindingSyntax<'_>) -> bool {
    binding
        .pattern()
        .as_::<IdentifierPatternSyntax<'_>>()
        .is_some_and(|name| {
            name.identifier()
                .text()
                .to_lowercase()
                .ends_with("delegate")
        })
        && !binding.accessor_block().is_some_and(has_getter)
}

fn has_getter(block: AccessorBlockSyntax<'_>) -> bool {
    let accessors = block.accessors();
    accessors
        .as_::<AccessorDeclListSyntax<'_>>()
        .is_none_or(|accessors| {
            accessors
                .iter()
                .any(|accessor| accessor.accessor_specifier().is_keyword(Keyword::Get))
        })
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "weak_delegate";

    #[test]
    fn only_direct_members_of_classes_are_checked() {
        for source in [
            "struct A { var delegate: B? }\n",
            "extension A { static var delegate: B? }\n",
            "class A {\n#if B\nvar delegate: B?\n#endif\n}\n",
        ] {
            assert!(positions(RULE, source).is_empty());
        }
    }

    #[test]
    fn several_variables_in_one_declaration_are_ignored() {
        let source = "class A { var delegate: B?, c: D? }\n";
        assert!(positions(RULE, source).is_empty());
    }

    #[test]
    fn variables_with_observers_are_stored() {
        let source = "class A { private var myDELEGATE: B? { willSet {} } }\n";
        assert_eq!(positions(RULE, source), [(1, 19)]);
    }
}
