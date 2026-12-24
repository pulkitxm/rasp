#![cfg(feature = "js")]

#[path = "support/prettier.rs"]
mod prettier;

use prettier::assert_matches_prettier;

const TS: &str = r#"class A {
  constructor(
    @ISomeServiceReporter private readonly _reporter: Pick<SomeServiceReporter, "stateHasChanged">,
    @Inject() private readonly short: B,
    @Inject()
    own: C,
  ) {}
}
"#;

#[test]
fn decorated_parameters_break_after_the_decorator() {
    assert_matches_prettier("parameter.ts", TS);
}
