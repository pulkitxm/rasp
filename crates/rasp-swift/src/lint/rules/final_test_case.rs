use super::Rule;
use crate::lint::attributes::has_modifier;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::test_classes::TestParents;
use crate::syntax::{ClassDeclSyntax, Keyword};

pub const RULE: Rule = Rule::warning("final_test_case", check).opt_in();

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let parents = TestParents::new(options);
    for class in file.nodes::<ClassDeclSyntax<'_>>() {
        let is_open = has_modifier(class.modifiers(), Keyword::Open);
        let is_final = has_modifier(class.modifiers(), Keyword::Final);
        if !is_open && !is_final && parents.has_child(class) {
            let position = class.name().start_position();
            report.at(position, "Test cases should be final");
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{fixed, positions_with};

    const RULE: &str = "final_test_case";

    #[test]
    fn keeps_classes_that_may_have_subclasses() {
        let source = "class B: XCTestCase {}\nclass C: B {}\n";
        assert_eq!(fixed(RULE, source), source);
    }

    #[test]
    fn configured_parents_are_added_to_the_known_ones() {
        let source = "class A: B {}\nclass C: QuickSpec {}\n";
        assert_eq!(
            positions_with(RULE, "{test_parent_classes: B}", source),
            [(1, 7), (2, 7)]
        );
    }
}
