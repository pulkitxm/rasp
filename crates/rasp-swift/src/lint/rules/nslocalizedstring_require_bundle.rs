use super::Rule;
use crate::lint::calls::{called_function, labeled_argument};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::FunctionCallExprSyntax;

pub const RULE: Rule = Rule::warning("nslocalizedstring_require_bundle", check).opt_in();

const REASON: &str =
    "Calls to NSLocalizedString should specify the bundle which contains the strings file";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        if called_function(call).is_some_and(|name| name.text() == "NSLocalizedString")
            && labeled_argument(call.arguments(), "bundle").is_none()
        {
            report.at(call.start_position(), REASON);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn needs_the_bundle_argument() {
        assert_marked(
            "nslocalizedstring_require_bundle",
            "",
            r#"↓NSLocalizedString("a", comment: "")
NSLocalizedString("a", bundle: b, comment: "")"#,
        );
    }
}
