use super::Rule;
use crate::lint::attributes::has_modifier;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ClassDeclSyntax, DeclReferenceExprSyntax, KeyPathPropertyComponentSyntax, Keyword,
    MemberAccessExprSyntax, SyntaxCollection, VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("self_in_property_initialization", check);

const REASON: &str = "`self` refers to the unapplied `NSObject.self()` method, which is likely not expected; make the variable `lazy` to be able to refer to the current instance or use `ClassName.self`";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    let references: Vec<usize> = file
        .nodes::<DeclReferenceExprSyntax<'_>>()
        .filter(|reference| refers_to_self(*reference))
        .map(|reference| reference.position())
        .collect();
    if references.is_empty() {
        return;
    }
    for variable in file.nodes::<VariableDeclSyntax<'_>>() {
        if !is_eager_property_of_class(variable) {
            continue;
        }
        let uses_self = variable
            .bindings()
            .iter()
            .filter_map(|binding| binding.initializer())
            .any(|initializer| {
                let first =
                    references.partition_point(|reference| *reference < initializer.position());
                references
                    .get(first)
                    .is_some_and(|reference| *reference < initializer.end_position())
            });
        if uses_self {
            report.at(variable.binding_specifier().start_position(), REASON);
        }
    }
}

fn refers_to_self(reference: DeclReferenceExprSyntax<'_>) -> bool {
    let is_member = reference.parent().is_some_and(|parent| {
        parent.is::<KeyPathPropertyComponentSyntax<'_>>()
            || (parent.is::<MemberAccessExprSyntax<'_>>()
                && reference.index_in_parent() == MemberAccessExprSyntax::DECL_NAME)
    });
    !is_member && reference.module_selector().is_none() && reference.base_name().text() == "self"
}

fn is_eager_property_of_class(variable: VariableDeclSyntax<'_>) -> bool {
    let modifiers = variable.modifiers();
    ![Keyword::Lazy, Keyword::Static, Keyword::Class]
        .into_iter()
        .any(|keyword| has_modifier(modifiers, keyword))
        && variable
            .ancestors()
            .nth(3)
            .is_some_and(|parent| parent.is::<ClassDeclSyntax<'_>>())
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "self_in_property_initialization";

    #[test]
    fn looks_at_every_initializer_of_a_stored_property() {
        let source = "class A {\nvar a = 1, b = f { [weak self] in self }\nvar c: Int { self.d }\nlazy var d = self\nlet e = { self.f }()\n}";
        assert_eq!(positions(RULE, source), [(2, 1), (5, 1)]);
    }

    #[test]
    fn ignores_types_and_key_paths() {
        assert!(positions(RULE, "class A { let x = { f(B.self, \\.self) }() }").is_empty());
        assert!(positions(RULE, "struct A { let x = { self }() }").is_empty());
    }
}
