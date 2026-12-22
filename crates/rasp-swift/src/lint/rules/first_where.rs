use super::Rule;
use crate::lint::calls::{as_call, called_member};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    DeclReferenceExprSyntax, ExprSyntax, FunctionCallExprSyntax, MemberAccessExprSyntax,
    StringLiteralExprSyntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("first_where", check).opt_in();

const REASON: &str = "Prefer using `.first(where:)` over `.filter { }.first` in collections";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in filters_followed_by(file, "first") {
        report.at(call.start_position(), REASON);
    }
}

pub fn filters_followed_by<'a>(
    file: &File<'a>,
    member: &str,
) -> impl Iterator<Item = FunctionCallExprSyntax<'a>> {
    file.nodes::<MemberAccessExprSyntax<'_>>()
        .filter(move |access| access.decl_name().base_name().text() == member)
        .filter_map(|access| access.base().and_then(as_call))
        .filter(|call| called_member(*call).is_some_and(|name| name.text() == "filter"))
        .filter(|call| {
            !call
                .arguments()
                .iter()
                .any(|argument| is_database_query(argument.expression()))
        })
}

fn is_database_query(argument: ExprSyntax<'_>) -> bool {
    argument.is::<StringLiteralExprSyntax<'_>>()
        || argument
            .as_::<FunctionCallExprSyntax<'_>>()
            .and_then(|call| {
                call.called_expression()
                    .as_::<DeclReferenceExprSyntax<'_>>()
            })
            .is_some_and(|called| called.base_name().text() == "NSPredicate")
}
