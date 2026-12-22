use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{DeclReferenceExprSyntax, FunctionCallExprSyntax, MemberAccessExprSyntax};

pub const RULE: Rule = Rule::warning("ns_number_init_as_function_reference", check);

const REASON: &str = "Passing `NSNumber.init` or `NSDecimalNumber.init` as a function reference is dangerous as it can cause the wrong initializer to be used, causing crashes; use `.init(value:)` instead";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for access in file.nodes::<MemberAccessExprSyntax<'_>>() {
        let name = access.decl_name();
        if name.base_name().text() == "init"
            && name.argument_names().is_none()
            && is_number(access)
            && !access
                .parent()
                .is_some_and(|parent| parent.is::<FunctionCallExprSyntax<'_>>())
        {
            report.at(access.start_position(), REASON);
        }
    }
}

fn is_number(access: MemberAccessExprSyntax<'_>) -> bool {
    access
        .base()
        .and_then(|base| base.as_::<DeclReferenceExprSyntax<'_>>())
        .is_some_and(|base| matches!(base.base_name().text(), "NSNumber" | "NSDecimalNumber"))
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    #[test]
    fn needs_a_reference_without_arguments() {
        let source = "let f = NSNumber.init\nNSNumber.init()\na.map(NSDecimalNumber.init(value:))\n(NSNumber.init)(value: 1)";
        assert_eq!(
            positions("ns_number_init_as_function_reference", source),
            [(1, 9), (4, 2)]
        );
    }
}
