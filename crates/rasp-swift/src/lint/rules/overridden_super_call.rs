use super::Rule;
use crate::lint::file::File;
use crate::lint::options::Options;
use crate::lint::report::Report;
use crate::lint::super_calls::overrides;

pub const RULE: Rule = Rule::warning("overridden_super_call", check).opt_in();

const METHODS: [&str; 24] = [
    "addChildViewController(_:)",
    "awakeFromNib()",
    "decodeRestorableState(with:)",
    "decodeRestorableStateWithCoder(_:)",
    "didReceiveMemoryWarning()",
    "encodeRestorableState(with:)",
    "encodeRestorableStateWithCoder(_:)",
    "invalidateLayout()",
    "invalidateLayout(with:)",
    "invalidateLayoutWithContext(_:)",
    "invokeTest()",
    "prepareForInterfaceBuilder()",
    "prepareForReuse()",
    "removeFromParentViewController()",
    "setEditing(_:animated:)",
    "transition(from:to:duration:options:animations:completion:)",
    "transitionCoordinator()",
    "transitionFromViewController(_:toViewController:duration:options:animations:completion:)",
    "updateConstraints()",
    "viewDidAppear(_:)",
    "viewDidDisappear(_:)",
    "viewDidLoad()",
    "viewWillAppear(_:)",
    "viewWillDisappear(_:)",
];

fn check(file: &File<'_>, options: &Options, report: &mut Report<'_, '_>) {
    for method in overrides(file, options, &METHODS) {
        let advice = match method.super_calls {
            0 => "should call to super function",
            1 => continue,
            _ => "should call to super only once",
        };
        report.at(
            method
                .body
                .left_brace()
                .end_position_before_trailing_trivia(),
            format!("Method '{}' {advice}", method.name),
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::lint::testing::{positions, positions_with};

    const RULE: &str = "overridden_super_call";
    const SOURCE: &str =
        "class A {\n  override func viewDidLoad() {}\n  override func b(c: Int, _ d: Int) {}\n}\n";

    #[test]
    fn methods_can_be_added() {
        let options = "{included: ['*', 'b(c:_:)']}";
        assert_eq!(positions_with(RULE, options, SOURCE), [(2, 32), (3, 38)]);
        let options = "{included: ['b(c:_:)']}";
        assert_eq!(positions_with(RULE, options, SOURCE), [(3, 38)]);
    }

    #[test]
    fn methods_can_be_excluded() {
        assert_eq!(positions(RULE, SOURCE), [(2, 32)]);
        for options in ["{excluded: ['viewDidLoad()']}", "{excluded: ['*']}"] {
            assert!(positions_with(RULE, options, SOURCE).is_empty());
        }
    }
}
