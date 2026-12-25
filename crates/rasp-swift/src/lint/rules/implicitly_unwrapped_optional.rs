use super::Rule;
use crate::lint::attributes::{has_attribute, has_modifier};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{ImplicitlyUnwrappedOptionalTypeSyntax, Keyword, VariableDeclSyntax};

pub const RULE: Rule = Rule::warning("implicitly_unwrapped_optional", check).opt_in();

const REASON: &str = "Implicitly unwrapped optionals should be avoided when possible";

const MODES: [&str; 3] = ["all_except_iboutlets", "all", "weak_except_iboutlets"];

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let mode = options.choice("mode", &MODES).unwrap_or(MODES[0]);
    let is_allowed = |variable: VariableDeclSyntax<'_>| match mode {
        "all" => false,
        "weak_except_iboutlets" => {
            has_attribute(variable.attributes(), "IBOutlet")
                || !(has_modifier(variable.modifiers(), Keyword::Weak)
                    || has_modifier(variable.modifiers(), Keyword::Unowned))
        }
        _ => has_attribute(variable.attributes(), "IBOutlet"),
    };
    for optional in file.nodes::<ImplicitlyUnwrappedOptionalTypeSyntax<'_>>() {
        let is_exempt = optional
            .ancestors()
            .filter_map(|ancestor| ancestor.as_::<VariableDeclSyntax<'_>>())
            .any(is_allowed);
        if !is_exempt {
            report.at(optional.start_position(), REASON);
        }
    }
}
