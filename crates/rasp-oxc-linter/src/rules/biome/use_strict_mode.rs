use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseStrictMode(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Enforce the use of the directive `"use strict"` in script files.
    ///
    /// ### Why is this bad?
    ///
    /// The JavaScript [strict mode](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Strict_mode) prohibits some obsolete JavaScript syntaxes and makes some slight semantic changes to allow more optimizations by JavaScript engines.
    /// EcmaScript modules are always in strict mode, while JavaScript scripts are by default in non-strict mode, also known as _sloppy mode_.
    /// A developer can add the `"use strict"` directive at the start of a script file to enable the strict mode in that file.
    ///
    /// Biome considers a CommonJS (`.cjs`) file as a script file.
    /// By default, Biome recognizes a JavaScript file (`.js`) as a module file, except if `"type": "commonjs"` is specified in `package.json`.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```cjs
    /// var a = 1;
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```cjs
    /// "use strict";
    ///
    /// var a = 1;
    /// ```
    UseStrictMode,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description = "Enforce the use of the directive `'use strict'` in script files.",
);

impl Rule for UseStrictMode {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useStrictMode", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useStrictMode", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
