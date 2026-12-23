use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclReferenceExprSyntax, IdentifierPatternSyntax, OptionalBindingConditionSyntax,
};

pub const RULE: Rule = Rule::warning("self_binding", check).opt_in();

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let expected = options.string("bind_identifier").unwrap_or("self");
    for binding in file.nodes::<OptionalBindingConditionSyntax<'_>>() {
        let Some(pattern) = binding.pattern().as_::<IdentifierPatternSyntax<'_>>() else {
            continue;
        };
        let name = pattern.identifier();
        let binds_self = match binding.initializer() {
            Some(initializer) => initializer
                .value()
                .as_::<DeclReferenceExprSyntax<'_>>()
                .is_some_and(|value| value.base_name().text() == "self"),
            None => name.text() == "self",
        };
        if !binds_self || name.text() == expected {
            continue;
        }
        report.at(
            name.start_position(),
            format!("`self` should always be re-bound to `{expected}`"),
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::fixed;

    #[test]
    fn keeps_what_only_types_could_rewrite_safely() {
        for source in [
            "if let this = self { a() }",
            "func f() { guard let self = self else { return }; bump() }",
        ] {
            assert_eq!(fixed("self_binding", source), source);
        }
    }
}
