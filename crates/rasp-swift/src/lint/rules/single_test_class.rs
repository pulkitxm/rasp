use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::test_classes::TestParents;

pub const RULE: Rule = Rule::warning("single_test_class", check).opt_in();

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    let classes: Vec<_> = TestParents::new(options).top_level_children(file).collect();
    if classes.len() < 2 {
        return;
    }
    for class in &classes {
        report.at(
            class.class_keyword().start_position(),
            format!("{} test classes found in this file", classes.len()),
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{positions, positions_with};

    const RULE: &str = "single_test_class";

    #[test]
    fn nested_classes_are_not_counted() {
        let source =
            "class A: XCTestCase { class B: XCTestCase {} }\nfunc c() { class D: XCTestCase {} }\n";
        assert!(positions(RULE, source).is_empty());
    }

    #[test]
    fn configured_parents_are_counted() {
        let source = "class A: XCTestCase {}\nfinal class B: C {}\n";
        assert!(positions(RULE, source).is_empty());
        let options = "{test_parent_classes: [C]}";
        assert_eq!(positions_with(RULE, options, source), [(1, 1), (2, 7)]);
    }
}
