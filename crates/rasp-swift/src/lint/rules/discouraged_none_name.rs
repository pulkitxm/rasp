use super::Rule;
use crate::lint::attributes::has_modifier;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    EnumCaseElementSyntax, IdentifierPatternSyntax, Keyword, SyntaxCollection, VariableDeclSyntax,
};

pub const RULE: Rule = Rule::warning("discouraged_none_name", check).opt_in();

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for element in file.nodes::<EnumCaseElementSyntax<'_>>() {
        if has_no_values(element) && is_none(element.name().text()) {
            report.at(element.name().start_position(), reason("`case`"));
        }
    }
    for variable in file.nodes::<VariableDeclSyntax<'_>>() {
        let kind = if has_modifier(variable.modifiers(), Keyword::Class) {
            "`class` member"
        } else if has_modifier(variable.modifiers(), Keyword::Static) {
            "`static` member"
        } else {
            continue;
        };
        let names_none = variable.bindings().iter().any(|binding| {
            binding
                .pattern()
                .as_::<IdentifierPatternSyntax<'_>>()
                .is_some_and(|pattern| is_none(pattern.identifier().text()))
        });
        if names_none {
            report.at(variable.start_position(), reason(kind));
        }
    }
}

fn has_no_values(element: EnumCaseElementSyntax<'_>) -> bool {
    element
        .parameter_clause()
        .is_none_or(|clause| clause.parameters().is_empty())
}

fn is_none(name: &str) -> bool {
    matches!(name, "none" | "`none`")
}

fn reason(kind: &str) -> String {
    format!(
        "Avoid naming {kind} `none` as the compiler can think you mean `Optional<T>.none`; \
         consider using an Optional value instead"
    )
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn reports_static_members_and_cases() {
        assert_marked(
            "discouraged_none_name",
            "",
            "enum A { case ↓none }\nstruct B { ↓static let none = 1; let none = 2 }\nenum C { case none(Int) }",
        );
    }
}
