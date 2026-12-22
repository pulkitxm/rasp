use super::Rule;
use crate::lint::calls::{called_member, closure_parameter, closure_parameters, only_closure};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{
    ClosureExprSyntax, DeclReferenceExprSyntax, FunctionCallExprSyntax, ReturnStmtSyntax,
    SyntaxCollection,
};

pub const RULE: Rule = Rule::warning("array_init", check).opt_in();

const REASON: &str =
    "Prefer using `Array(seq)` over `seq.map { $0 }` to convert a sequence into an Array";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if let Some(name) = called_member(call).filter(|name| name.text() == "map")
            && only_closure(call).is_some_and(returns_its_parameter)
        {
            report.at(name.start_position(), REASON);
        }
    }
}

fn returns_its_parameter(closure: ClosureExprSyntax<'_>) -> bool {
    let Some(parameter) = closure_parameter(closure) else {
        return false;
    };
    let is_labeled = closure_parameters(closure).is_some_and(|parameters| {
        parameters
            .iter()
            .any(|parameter| parameter.second_name().is_some())
    });
    if is_labeled {
        return false;
    }
    let Some(statement) = closure.statements().only() else {
        return false;
    };
    let item = statement.item();
    let value = match item.as_::<ReturnStmtSyntax<'_>>() {
        Some(returned) => returned.expression().map(|value| *value),
        None => Some(item),
    };
    value
        .and_then(|value| value.as_::<DeclReferenceExprSyntax<'_>>())
        .is_some_and(|name| name.base_name().text() == parameter)
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn needs_the_unchanged_element() {
        assert_marked(
            "array_init",
            "",
            "a.↓map { item in item }\na.map { (first item: Int) in item }\na.↓map { $0 }.b\na.map { b; $0 }",
        );
    }
}
