use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    AccessorBlockSyntax, AccessorDeclListSyntax, AccessorDeclSyntax, Keyword, SubscriptDeclSyntax,
    SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("implicit_getter", check);

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for block in file.nodes::<AccessorBlockSyntax<'_>>() {
        let Some(getter) = plain_getter(block) else {
            continue;
        };
        let kind = if block
            .parent()
            .is_some_and(|parent| parent.is::<SubscriptDeclSyntax<'_>>())
        {
            "subscripts"
        } else {
            "properties"
        };
        report.at(
            getter.start_position(),
            format!("Computed read-only {kind} should avoid using the get keyword"),
        );
    }
}

fn plain_getter(block: AccessorBlockSyntax<'_>) -> Option<AccessorDeclSyntax<'_>> {
    let accessor = block
        .accessors()
        .as_::<AccessorDeclListSyntax<'_>>()?
        .only()?;
    let is_plain = accessor.accessor_specifier().is_keyword(Keyword::Get)
        && accessor.attributes().is_empty()
        && accessor.modifiers().is_empty()
        && accessor.effect_specifiers().is_none()
        && accessor.body().is_some();
    is_plain.then_some(accessor)
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::{assert_marked, violations};

    const RULE: &str = "implicit_getter";

    #[test]
    fn nested_and_later_bindings_are_found() {
        let nested = "var a: Int { ↓get { struct B { var c: Int { ↓get { 1 } } } } }";
        assert_marked(RULE, "", nested);
        assert_marked(RULE, "", "let a = 1, b: Int { ↓get { 1 } }");
    }

    #[test]
    fn a_getter_with_company_stays() {
        assert_marked(RULE, "", "var a: Int { get { 1 } willSet {} }");
        assert_marked(RULE, "", "var a: Int { get throws { 1 } }");
        assert_marked(RULE, "", "var a: Int { get }");
    }

    #[test]
    fn subscripts_have_their_own_reason() {
        let found = violations(
            RULE,
            "",
            "struct A { subscript(a: Int) -> Int { get { 1 } } }",
        );
        assert_eq!(
            found[0].reason,
            "Computed read-only subscripts should avoid using the get keyword"
        );
    }
}
