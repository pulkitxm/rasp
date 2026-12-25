use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::super_calls::overrides;

pub const RULE: Rule = Rule::warning("prohibited_super_call", check).opt_in();

const METHODS: [&str; 4] = [
    "doCommand(by:)",
    "loadView()",
    "providePlaceholder(at:completionHandler:)",
    "updateLayer()",
];

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    for method in overrides(file, options, &METHODS) {
        if method.super_calls > 0 {
            report.at(
                method
                    .body
                    .left_brace()
                    .end_position_before_trailing_trivia(),
                format!("Method '{}' should not call to super function", method.name),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::positions;

    const RULE: &str = "prohibited_super_call";

    #[test]
    fn only_overridden_instance_methods_are_checked() {
        let source = "override class func loadView() { super.loadView() }\n";
        assert!(positions(RULE, source).is_empty());
        assert!(positions(RULE, "func loadView() { super.loadView() }\n").is_empty());
    }

    #[test]
    fn calls_to_other_methods_are_allowed() {
        let source = "override func loadView() { super.a(); self.loadView() }\n";
        assert!(positions(RULE, source).is_empty());
    }
}
