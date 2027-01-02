use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoScriptUrl(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow `javascript:` URLs.
    ///
    /// ### Why is this bad?
    ///
    /// Using `javascript:` URLs is considered a form of `eval` and can be a security risk.
    /// These URLs can execute arbitrary JavaScript code, which can lead to cross-site scripting (XSS) vulnerabilities.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```jsx
    /// <a href="javascript:void(0)">Click me</a>
    /// ```
    ///
    /// ```jsx
    /// <a href="javascript:alert('XSS')">Click me</a>
    /// ```
    ///
    /// ```js
    /// React.createElement('a', { href: 'javascript:void(0)' });
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```jsx
    /// <a href="https://example.com">Click me</a>
    /// ```
    ///
    /// ```jsx
    /// <a href="/path/to/page">Click me</a>
    /// ```
    ///
    /// ```jsx
    /// <a href="#section">Click me</a>
    /// ```
    NoScriptUrl,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Disallow `javascript:` URLs.",
);

impl Rule for NoScriptUrl {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noScriptUrl", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noScriptUrl", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
