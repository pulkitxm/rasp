use super::Rule;
use crate::lint::attributes::{attribute_name, attributes, has_modifier};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AccessorDeclListSyntax, IdentifierTypeSyntax, Keyword, NilLiteralExprSyntax,
    OptionalTypeSyntax, PatternBindingSyntax, SyntaxCollection, TypeSyntax, VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("implicit_optional_initialization", check)
    .with_aliases(&["redundant_optional_initialization"]);

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let never = options.choice("style", &["always", "never"]) == Some("never");
    let ignored = options.strings("ignore_attributes").unwrap_or_default();
    for variable in file.nodes::<VariableDeclSyntax<'_>>() {
        if !variable.binding_specifier().is_keyword(Keyword::Var)
            || has_modifier(variable.modifiers(), Keyword::Lazy)
            || attributes(variable.attributes())
                .filter_map(attribute_name)
                .any(|name| ignored.iter().any(|ignored| ignored == name))
        {
            continue;
        }
        for binding in variable.bindings().iter() {
            check_binding(file, binding, never, report);
        }
    }
}

fn check_binding<'a>(
    file: &File<'a>,
    binding: PatternBindingSyntax<'a>,
    never: bool,
    report: &mut Report<'_, '_>,
) {
    let Some(annotation) = binding.type_annotation() else {
        return;
    };
    if !is_optional(annotation.type_()) || is_computed(binding) {
        return;
    }
    let position = binding.pattern().start_position();
    let end = annotation.end_position_before_trailing_trivia();
    match binding.initializer() {
        None if never => {
            report.at(position, "Optional should be explicitly initialized to nil");
            report.edit(position, end..end, " = nil");
        }
        Some(initializer) if !never && initializer.value().is::<NilLiteralExprSyntax<'_>>() => {
            report.at(
                position,
                "Optional should be implicitly initialized without nil",
            );
            let is_glued =
                binding.accessor_block().is_some() && initializer.trailing_trivia().is_empty();
            let start = if is_glued {
                initializer.start_position()
            } else {
                end
            };
            let initializer_end = initializer.end_position_before_trailing_trivia();
            if file.comments_between(end, initializer_end).is_empty() {
                report.edit(position, start..initializer_end, "");
            }
        }
        _ => {}
    }
}

fn is_optional(type_: TypeSyntax<'_>) -> bool {
    type_.is::<OptionalTypeSyntax<'_>>()
        || type_.as_::<IdentifierTypeSyntax<'_>>().is_some_and(|name| {
            name.name().text() == "Optional"
                && name
                    .generic_argument_clause()
                    .is_some_and(|clause| clause.arguments().len() == 1)
        })
}

fn is_computed(binding: PatternBindingSyntax<'_>) -> bool {
    binding.accessor_block().is_some_and(|block| {
        block
            .accessors()
            .as_::<AccessorDeclListSyntax<'_>>()
            .is_none_or(|accessors| {
                accessors.iter().any(|accessor| {
                    !matches!(
                        accessor.accessor_specifier().keyword(),
                        Some(Keyword::WillSet | Keyword::DidSet)
                    )
                })
            })
    })
}

#[cfg(test)]
mod tests {
    use crate::lint::layout_testing::{fixed, positions};

    const RULE: &str = "implicit_optional_initialization";
    const NEVER: &str = "implicit_optional_initialization: {style: never}";

    #[test]
    fn keeps_comments_and_commas_in_place() {
        let kept = "var x: Int? /* a */ = nil";
        assert_eq!(positions(RULE, "", kept), [(1, Some(5))]);
        assert_eq!(fixed(RULE, "", kept), kept);
        assert_eq!(
            fixed(RULE, "", "var x: Int? = nil, // a\n    y: Int? = nil"),
            "var x: Int?, // a\n    y: Int?"
        );
        assert_eq!(
            fixed(RULE, "", "var x: Int? = nil{ didSet {} }"),
            "var x: Int? { didSet {} }"
        );
    }

    #[test]
    fn never_replaces_a_value() {
        assert!(positions(RULE, NEVER, "var x: Int? = 1").is_empty());
        assert_eq!(
            fixed(RULE, NEVER, "var x: Int?, y: Int? = 1"),
            "var x: Int? = nil, y: Int? = 1"
        );
    }

    #[test]
    fn obeys_commands_with_the_old_name() {
        let source = "// swiftlint:disable redundant_optional_initialization\nvar x: Int? = nil";
        assert!(positions(RULE, "", source).is_empty());
    }
}
