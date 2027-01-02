use oxc_macros::declare_oxc_lint;
use schemars::JsonSchema;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseJsxKeyInIterable(BiomeRule);

#[expect(dead_code)]
#[derive(JsonSchema)]
#[schemars(rename_all = "camelCase")]
pub struct UseJsxKeyInIterableConfig {
    /// Whether `<></>` without a key is reported. The default is false.
    check_shorthand_fragments: Option<bool>,
}

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow missing key props in iterators/collection literals.
    ///
    /// ### Why is this bad?
    ///
    /// Warn if an element that likely requires a key prop--namely, one present in an array literal or an arrow function expression.
    /// Check out React documentation for [explanation on the why does React need keys.](https://react.dev/learn/rendering-lists#why-does-react-need-keys)
    ///
    /// This rule is intended for use in both React and Qwik applications to prevent missing key props in JSX elements inside iterators.
    /// It does not report diagnostics in Astro files.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```jsx
    /// [<Hello />];
    /// ```
    /// ```jsx
    /// {items.map(item => <li>{item}</li>)}
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```jsx
    /// [<Hello key="first" />, <Hello key="second" />, <Hello key="third" />];
    /// {items.map(item => <li key={item.id}>{item}</li>)}
    /// ```
    ///
    /// ### Options
    ///
    /// ### checkShorthandFragments
    ///
    /// React fragments can not only be created with `<React.Fragment>`, but also with shorthand
    /// fragments (`<></>`). To also check if those require a key, pass `true` to this option.
    ///
    /// ```json
    /// {
    ///     "options": {
    ///         "checkShorthandFragments": true
    ///     }
    /// }
    /// ```
    /// ```jsx
    /// data.map((x) => <>{x}</>);
    /// ```
    UseJsxKeyInIterable,
    biome,
    nursery,
    config = UseJsxKeyInIterableConfig,
    version = "0.2.0",
    short_description = "Disallow missing key props in iterators/collection literals.",
);

impl Rule for UseJsxKeyInIterable {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useJsxKeyInIterable", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useJsxKeyInIterable", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
