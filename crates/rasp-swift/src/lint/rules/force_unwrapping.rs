use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ExprSyntax, ForceUnwrapExprSyntax, FunctionCallExprSyntax, StringLiteralExprSyntax,
    StringSegmentSyntax, SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("force_unwrapping", check).opt_in();

const REASON: &str = "Force unwrapping should be avoided";
const IGNORED: [&str; 5] = [
    "Data(hexString:)",
    "NSImage(named:)",
    "NSURL(string:)",
    "UIImage(named:)",
    "URL(string:)",
];

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let ignored = options
        .strings("ignored_literal_argument_functions")
        .unwrap_or_else(|| IGNORED.map(str::to_owned).to_vec());
    for unwrap in file.nodes::<ForceUnwrapExprSyntax<'_>>() {
        let is_ignored = function_with_literals(unwrap.expression())
            .is_some_and(|function| ignored.contains(&function));
        if !is_ignored {
            report.at(unwrap.exclamation_mark().start_position(), REASON);
        }
    }
}

fn function_with_literals(expression: ExprSyntax<'_>) -> Option<String> {
    let call = expression.as_::<FunctionCallExprSyntax<'_>>()?;
    let arguments = call.arguments();
    if arguments.is_empty()
        || !arguments
            .iter()
            .all(|argument| is_plain_string(argument.expression()))
    {
        return None;
    }
    let called = call.called_expression().trimmed_description();
    let mut function = called.strip_suffix(".init").unwrap_or(&called).to_owned();
    function.push('(');
    for argument in arguments.iter() {
        function.push_str(argument.label().map_or("_", |label| label.text()));
        function.push(':');
    }
    function.push(')');
    Some(function)
}

fn is_plain_string(expression: ExprSyntax<'_>) -> bool {
    expression
        .as_::<StringLiteralExprSyntax<'_>>()
        .is_some_and(|literal| {
            literal
                .segments()
                .iter()
                .all(|segment| segment.is::<StringSegmentSyntax<'_>>())
        })
}
