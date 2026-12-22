use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::quick::calls_in_specs;
use crate::lint::report::Report;

pub const RULE: Rule = Rule::warning("quick_discouraged_pending_test", check).opt_in();

const PENDING: &[&str] = &["pending", "xdescribe", "xcontext", "xit", "xitBehavesLike"];

fn check(file: &File<'_>, _options: &Options, report: &mut Report<'_, '_>) {
    for call in calls_in_specs(file, PENDING) {
        report.at(
            call.start_position(),
            "This test won't run as long as it's marked pending",
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "quick_discouraged_pending_test";

    #[test]
    fn only_specs_count() {
        for (scope, count) in [
            ("class A: B { override func spec()", 1),
            ("class A: B { func spec()", 0),
            ("class A: B { override func spec(b: C)", 0),
            ("class A { override func spec()", 0),
            ("extension A: B { override func spec()", 0),
        ] {
            let source = format!("{scope} {{ b {{ xit() }} }} }}\n");
            assert_eq!(positions(RULE, &source).len(), count, "{scope}");
        }
    }

    #[test]
    fn stored_closures_do_not_count() {
        assert!(positions(RULE, "let a = { xit() }\nfunc b() { xit() }\n").is_empty());
    }
}
