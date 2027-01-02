use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseJsonImportAttributes(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Enforces the use of `with { type: "json" }` for JSON module imports.
    ///
    /// ### Why is this bad?
    ///
    /// ECMAScript modules can import JSON modules. However, the specific import assertion `with { type: "json" }`
    /// is required to inform the JavaScript runtime that the imported file should be parsed as JSON.
    /// Omitting this assertion can lead to runtime errors or misinterpretation of the imported module.
    ///
    /// This rule ensures that all imports of `.json` files include this assertion.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// import jsonData from './data.json';
    /// ```
    ///
    /// ```js
    /// import jsonData from './data.json' with { someOtherAttribute: "value" };
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// import jsonData from './data.json' with { type: "json" };
    ///
    /// import jsonData from './data.json' with { type: "json", other: "value" };
    ///
    /// import code from './script.js'; // Not a JSON import
    /// ```
    UseJsonImportAttributes,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description = "Enforces the use of `with { type: 'json' }` for JSON module imports.",
);

impl Rule for UseJsonImportAttributes {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useJsonImportAttributes", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useJsonImportAttributes", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
