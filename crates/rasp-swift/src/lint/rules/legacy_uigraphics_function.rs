use super::Rule;
use crate::lint::calls::called_function;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::FunctionCallExprSyntax;

pub const RULE: Rule = Rule::warning("legacy_uigraphics_function", check).opt_in();

const REASON: &str = "Prefer using `UIGraphicsImageRenderer` over legacy functions";
const LEGACY: [&str; 4] = [
    "UIGraphicsBeginImageContext",
    "UIGraphicsBeginImageContextWithOptions",
    "UIGraphicsEndImageContext",
    "UIGraphicsGetImageFromCurrentImageContext",
];

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if called_function(call).is_some_and(|name| LEGACY.contains(&name.text())) {
            report.at(call.start_position(), REASON);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn ignores_other_functions() {
        assert_marked(
            "legacy_uigraphics_function",
            "",
            "↓UIGraphicsBeginImageContext(a)\nUIGraphicsGetCurrentContext()",
        );
    }
}
