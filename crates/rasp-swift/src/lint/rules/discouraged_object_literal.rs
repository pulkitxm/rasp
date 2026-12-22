use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::MacroExpansionExprSyntax;

pub const RULE: Rule = Rule::warning("discouraged_object_literal", check).opt_in();

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let image = options.bool("image_literal", true);
    let color = options.bool("color_literal", true);
    for literal in file.nodes::<MacroExpansionExprSyntax<'_>>() {
        let is_discouraged = match literal.macro_name().text() {
            "imageLiteral" => image,
            "colorLiteral" => color,
            _ => false,
        };
        if is_discouraged {
            report.at(
                literal.start_position(),
                "Prefer initializers over object literals",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::marked::assert_marked;

    #[test]
    fn checks_only_the_enabled_literals() {
        assert_marked(
            "discouraged_object_literal",
            "{color_literal: false}",
            r#"_ = ↓#imageLiteral(resourceName: "a")
_ = #colorLiteral(red: 1, green: 1, blue: 1, alpha: 1)"#,
        );
    }
}
