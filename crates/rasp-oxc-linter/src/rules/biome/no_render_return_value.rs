use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoRenderReturnValue(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Prevent the usage of the return value of `React.render`.
    ///
    /// ### Why is this bad?
    ///
    /// > `ReactDOM.render()` currently returns a reference to the root `ReactComponent` instance. However, using this return value is legacy
    /// and should be avoided because future versions of React may render components asynchronously in some cases.
    /// If you need a reference to the root `ReactComponent` instance, the preferred solution is to attach a [callback ref](https://reactjs.org/docs/refs-and-the-dom.html#callback-refs)
    /// to the root element.
    ///
    /// Source: [ReactDOM documentation](https://facebook.github.io/react/docs/react-dom.html#render)
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```jsx
    /// const foo = ReactDOM.render(<div />, document.body);
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```jsx
    /// ReactDOM.render(<div />, document.body);
    /// ```
    NoRenderReturnValue,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Prevent the usage of the return value of `React.render`.",
);

impl Rule for NoRenderReturnValue {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noRenderReturnValue", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noRenderReturnValue", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
