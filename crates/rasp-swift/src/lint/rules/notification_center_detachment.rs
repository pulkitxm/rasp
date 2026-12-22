use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclReferenceExprSyntax, DeinitializerDeclSyntax, ExprSyntax, FunctionCallExprSyntax,
    MemberAccessExprSyntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("notification_center_detachment", check);

const REASON: &str = "An object should only remove itself as an observer in `deinit`";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if removes_self(call)
            && !call
                .ancestors()
                .any(|ancestor| ancestor.is::<DeinitializerDeclSyntax<'_>>())
        {
            report.at(call.start_position(), REASON);
        }
    }
}

fn removes_self(call: FunctionCallExprSyntax<'_>) -> bool {
    let argument = call.arguments().only();
    call.trailing_closure().is_none()
        && argument.is_some_and(|argument| {
            argument.label().is_none() && is_name(argument.expression(), "self")
        })
        && base_of(call.called_expression(), "removeObserver")
            .and_then(|center| base_of(center, "default"))
            .is_some_and(|center| is_name(center, "NotificationCenter"))
}

fn base_of<'a>(expression: ExprSyntax<'a>, member: &str) -> Option<ExprSyntax<'a>> {
    let access = expression.as_::<MemberAccessExprSyntax<'_>>()?;
    let name = access.decl_name().base_name().text();
    access.base().filter(|_| name == member)
}

fn is_name(expression: ExprSyntax<'_>, name: &str) -> bool {
    expression
        .as_::<DeclReferenceExprSyntax<'_>>()
        .is_some_and(|reference| reference.base_name().text() == name)
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "notification_center_detachment";

    #[test]
    fn allows_everything_inside_deinit() {
        let source = "class A {\ndeinit { f { NotificationCenter.default.removeObserver(self) } }\ninit() { NotificationCenter.default.removeObserver(self) }\n}";
        assert_eq!(positions(RULE, source), [(3, 10)]);
    }

    #[test]
    fn needs_the_whole_object() {
        let source = "NotificationCenter.default.removeObserver(self, name: a, object: b)";
        assert!(positions(RULE, source).is_empty());
    }
}
