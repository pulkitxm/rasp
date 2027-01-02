use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoRedundantUseStrict(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Prevents from having redundant `"use strict"`.
    ///
    /// ### Why is this bad?
    ///
    /// The directive `"use strict"` <a href="https://262.ecma-international.org/6.0/#sec-strict-mode-code">**isn't** needed</a> in an ESM module.
    /// This includes `.mjs` files, or `.js` files inside projects where the `package.json` defines the library as a module:
    ///
    /// ```json,ignore
    /// {
    ///    "type": "module"
    /// }
    /// ```
    ///
    /// If the type is undefined, ESM module is assumed.
    /// CommonJS files (`.cjs`, or `.js` files inside a project with `"type": "commonjs"`) are in non-strict mode.
    /// For them, the directive `"use strict"` is accepted and advised.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    /// ```cjs
    /// "use strict";
    /// function foo() {
    ///  	"use strict";
    /// }
    /// ```
    /// ```cjs
    /// "use strict";
    /// "use strict";
    ///
    /// function foo() {
    ///
    /// }
    /// ```
    /// ```cjs
    /// function foo() {
    /// "use strict";
    /// "use strict";
    /// }
    /// ```
    /// ```cjs
    /// class C1 {
    /// 	test() {
    /// 		"use strict";
    /// 	}
    /// }
    /// ```
    /// ```cjs
    /// const C2 = class {
    /// 	test() {
    /// 		"use strict";
    /// 	}
    /// };
    ///
    /// ```
    /// Examples of **correct** code for this rule:
    /// ```cjs
    /// function foo() {
    ///
    /// }
    /// ```
    /// ```cjs
    ///  function foo() {
    ///     "use strict";
    /// }
    /// function bar() {
    ///     "use strict";
    /// }
    /// ```
    NoRedundantUseStrict,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description = "Prevents from having redundant `'use strict'`.",
);

impl Rule for NoRedundantUseStrict {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noRedundantUseStrict", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        if ctx.source_text().contains("use strict") {
            self.0.run_as_script("noRedundantUseStrict", ctx);
        }
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
