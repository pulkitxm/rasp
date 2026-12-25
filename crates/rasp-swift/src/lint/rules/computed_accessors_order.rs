use super::Rule;
use crate::lint::accessors::{accessors, owner_kind};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{AccessorBlockSyntax, AccessorDeclSyntax, Keyword};

pub const RULE: Rule = Rule::warning("computed_accessors_order", check);

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let is_setter_first = options.choice("order", &["get_set", "set_get"]) == Some("set_get");
    let (wrong, advice) = if is_setter_first {
        (
            [Keyword::Get, Keyword::Set],
            "first declare the setter and then the getter",
        )
    } else {
        (
            [Keyword::Set, Keyword::Get],
            "first declare the getter and then the setter",
        )
    };
    for block in file.nodes::<AccessorBlockSyntax<'_>>() {
        if let [first, second] = accessors(block)[..]
            && is_computed(first, wrong[0])
            && is_computed(second, wrong[1])
        {
            let kind = owner_kind(block);
            report.at(
                first.start_position(),
                format!("Computed {kind} should {advice}"),
            );
        }
    }
}

fn is_computed(accessor: AccessorDeclSyntax<'_>, keyword: Keyword) -> bool {
    accessor.accessor_specifier().is_keyword(keyword) && accessor.body().is_some()
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::{assert_marked, violations};

    const RULE: &str = "computed_accessors_order";

    #[test]
    fn the_order_is_an_option() {
        let options = "{order: set_get}";
        assert_marked(RULE, options, "var a: Int { ↓get { 1 } set {} }");
        assert_marked(RULE, options, "var a: Int { set {} get { 1 } }");
        let found = violations(
            RULE,
            options,
            "subscript(a: Int) -> Int { get { 1 } set {} }",
        );
        assert_eq!(
            found[0].reason,
            "Computed subscripts should first declare the setter and then the getter"
        );
    }

    #[test]
    fn only_pairs_with_bodies_have_an_order() {
        assert_marked(RULE, "", "protocol A { var a: Int { set get } }");
        assert_marked(RULE, "", "var a: Int { init {} set {} get { 1 } }");
        assert_marked(RULE, "", "var a: Int { ↓@b set {} mutating get { 1 } }");
    }
}
