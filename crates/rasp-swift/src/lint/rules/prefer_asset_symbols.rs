use super::Rule;
use crate::lint::calls::is_plain_string;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{FunctionCallExprSyntax, SyntaxCollection};

pub const RULE: Rule = Rule::warning("prefer_asset_symbols", check).opt_in();

const REASON: &str = "Prefer using asset symbols over string-based image initialization";

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in file.nodes::<FunctionCallExprSyntax<'_>>() {
        let called = file.text(*call.called_expression());
        let type_name = called.strip_suffix("init").map_or(called, |base| {
            base.trim_end().trim_end_matches('.').trim_end()
        });
        let label = match type_name {
            "Image" => None,
            "UIImage" => Some("named"),
            _ => continue,
        };
        let names_an_asset = call.arguments().first().is_some_and(|argument| {
            argument.label().map(|label| label.text()) == label
                && is_plain_string(argument.expression())
        });
        if names_an_asset {
            report.at(call.start_position(), REASON);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn needs_a_constant_name_first() {
        assert_marked(
            "prefer_asset_symbols",
            "",
            r#"↓Image("a", bundle: b)
Image(systemName: "a")
↓UIImage.init(named: "a")
UIImage("a")"#,
        );
    }
}
