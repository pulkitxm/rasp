use super::Rule;
use crate::lint::attributes::has_attribute;
use crate::lint::file::File;
use crate::lint::modifiers::remove_modifier;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{Keyword, SyntaxCollection, VariableDeclSyntax};

pub const RULE: Rule = Rule::warning("strong_iboutlet", check).opt_in();

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for variable in file.nodes::<VariableDeclSyntax<'_>>() {
        if !has_attribute(variable.attributes(), "IBOutlet") {
            continue;
        }
        let ownership = variable.modifiers().iter().find(|modifier| {
            matches!(
                modifier.name().keyword(),
                Some(Keyword::Weak | Keyword::Unowned)
            )
        });
        if let Some(modifier) = ownership {
            report.at(
                modifier.start_position(),
                "@IBOutlets shouldn't be declared as weak",
            );
            remove_modifier(modifier, file, report);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::fixed;

    const RULE: &str = "strong_iboutlet";

    #[test]
    fn the_correction_keeps_comments_and_lines() {
        for (source, expected) in [
            (
                "@IBOutlet /* a */ weak /* b */ var c: D?\n",
                "@IBOutlet /* a */ /* b */ var c: D?\n",
            ),
            ("@IBOutlet\n  weak var c: D?\n", "@IBOutlet\n  var c: D?\n"),
            (
                "@IBOutlet unowned(unsafe) var c: D\n",
                "@IBOutlet var c: D\n",
            ),
        ] {
            assert_eq!(fixed(RULE, source), expected);
        }
    }
}
