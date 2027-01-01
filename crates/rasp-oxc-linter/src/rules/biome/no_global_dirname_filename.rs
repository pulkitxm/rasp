use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoGlobalDirnameFilename(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow the use of `__dirname` and `__filename` in the global scope.
    ///
    /// ### Why is this bad?
    ///
    /// They are [not available in ES modules](https://nodejs.org/api/esm.html#esm_no_filename_or_dirname).
    /// Starting with Node.js 20.11, `import.meta.dirname` and `import.meta.filename` have been introduced in ES modules, providing identical functionality to `__dirname` and `__filename` in CommonJS (CJS).
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// const dirname = __dirname;
    /// ```
    ///
    /// ```js
    /// const filename = __filename;
    /// ```
    ///
    /// ```
    /// const foo = { __filename }
    /// ```
    ///
    /// ```js
    /// if (__dirname.startsWith("/project/src/")) {}
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// const dirname = import.meta.dirname
    /// const filename = import.meta.filename
    /// const foo = {__filename: import.meta.filename };
    /// if (import.meta.dirname.startsWith("/project/src/")) {}
    /// ```
    NoGlobalDirnameFilename,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description = "Disallow the use of `__dirname` and `__filename` in the global scope.",
);

impl Rule for NoGlobalDirnameFilename {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noGlobalDirnameFilename", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noGlobalDirnameFilename", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
