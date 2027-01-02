use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoArrayIndexKey(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Discourage the usage of Array index in keys.
    ///
    /// ### Why is this bad?
    ///
    /// > We don’t recommend using indexes for keys if the order of items may change.
    /// This can negatively impact performance and may cause issues with component state.
    /// Check out Robin Pokorny’s article for an
    /// [in-depth explanation on the negative impacts of using an index as a key](https://robinpokorny.com/blog/index-as-a-key-is-an-anti-pattern/).
    /// If you choose not to assign an explicit key to list items then React will default to using indexes as keys.
    ///
    /// Source [React documentation](https://reactjs.org/docs/lists-and-keys.html#keys)
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```jsx
    /// something.forEach((Element, index) => {
    ///     <Component key={index} >foo</Component>
    /// });
    /// ```
    ///
    /// ```jsx
    /// React.Children.map(this.props.children, (child, index) => (
    ///     React.cloneElement(child, { key: index })
    /// ))
    /// ```
    ///
    /// ```jsx
    /// something.forEach((Element, index) => {
    ///     <Component key={`test-key-${index}`} >foo</Component>
    /// });
    /// ```
    ///
    /// ```jsx
    /// something.forEach((Element, index) => {
    ///     <Component key={"test" + index} >foo</Component>
    /// });
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    /// ```jsx
    /// something.forEach((item) => {
    ///     <Component key={item.id} >foo</Component>
    /// });
    /// ```
    ///
    /// ```jsx
    /// something.forEach((item) => {
    ///     <Component key={item.baz.foo} >foo</Component>
    /// });
    /// ```
    NoArrayIndexKey,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Discourage the usage of Array index in keys.",
);

impl Rule for NoArrayIndexKey {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noArrayIndexKey", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noArrayIndexKey", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
