use super::Rule;
use crate::lint::attributes::{has_attribute, has_private_modifier, mentions_private};
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::syntax::{SyntaxKind, VariableDeclSyntax};

pub const RULE: Rule = Rule::warning("private_outlet", check).opt_in();

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let allows_private_set = options.bool("allow_private_set", false);
    for variable in file.nodes::<VariableDeclSyntax<'_>>() {
        let is_member = variable
            .parent()
            .is_some_and(|parent| parent.kind() == SyntaxKind::MemberBlockItem);
        let is_private = has_private_modifier(variable.modifiers())
            || (allows_private_set && mentions_private(variable.modifiers()));
        if is_member && !is_private && has_attribute(variable.attributes(), "IBOutlet") {
            report.at(
                variable.binding_specifier().start_position(),
                "IBOutlets should be private to avoid leaking UIKit to higher layers",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{positions, positions_with};

    const RULE: &str = "private_outlet";

    #[test]
    fn only_members_are_checked() {
        assert!(positions(RULE, "@IBOutlet var a: B?\n").is_empty());
        let source = "private extension A { @IBOutlet var b: C? }\n";
        assert_eq!(positions(RULE, source), [(1, 33)]);
    }

    #[test]
    fn a_setter_level_makes_a_private_outlet_visible() {
        let source = "class A { @IBOutlet private public(set) var b: C? }\n";
        assert_eq!(positions(RULE, source), [(1, 41)]);
        assert!(positions_with(RULE, "{allow_private_set: true}", source).is_empty());
    }

    #[test]
    fn other_setter_levels_are_not_private() {
        let source = "class A { @IBOutlet internal(set) var b: C? }\n";
        let options = "{allow_private_set: true}";
        assert_eq!(positions_with(RULE, options, source), [(1, 35)]);
    }
}
