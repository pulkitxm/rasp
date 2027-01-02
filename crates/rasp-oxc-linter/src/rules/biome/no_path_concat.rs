use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoPathConcat(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow building file paths and URLs by joining strings to `__dirname`, `__filename`, or `import.meta` values.
    ///
    /// ### Why is this bad?
    ///
    /// In Node.js, `__dirname` and `__filename` hold the folder and the path of the current file.
    /// `import.meta.dirname` and `import.meta.filename` hold the same values in ES modules.
    /// Adding a string to one of them is a common way to point at another file,
    /// but the character that separates folders depends on the operating system:
    /// Windows uses `\`, while Linux and macOS use `/`.
    /// Joining strings can also leave two separators in a row.
    ///
    /// Use `path.join()` or `path.resolve()` from the `node:path` module instead.
    /// They insert the right separator for the system the code runs on.
    ///
    /// `import.meta.url` is a URL such as `file:///project/src/index.js`, not a file path.
    /// Adding `/foo.js` to it gives `file:///project/src/index.js/foo.js`, which doesn't point to a file next to the current one.
    /// Use `new URL()` to build a URL that is relative to `import.meta.url`.
    ///
    /// The rule reports one of these values only when the text added right after it starts with `/`, `\`,
    /// or the `sep` value of the `node:path` module.
    /// Adding other text, such as a file extension, is allowed.
    /// The rule doesn't look up the value of a variable that is added, so `__dirname + suffix` is never reported.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// const fullPath = __dirname + "/foo.js";
    /// ```
    ///
    /// ```js
    /// const fullPath = `${__filename}/foo.js`;
    /// ```
    ///
    /// ```js
    /// const fullPath = import.meta.dirname + "/foo.js";
    /// ```
    ///
    /// ```js
    /// import path from "node:path";
    /// const fullPath = __dirname + path.sep + "foo.js";
    /// ```
    ///
    /// ```js
    /// const fullUrl = import.meta.url + "/foo.js";
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// import path from "node:path";
    ///
    /// const fullPath1 = path.join(__dirname, "foo.js");
    /// const fullPath2 = path.resolve(import.meta.dirname, "foo.js");
    /// const fullPath3 = __filename + ".map";
    /// const fullPath4 = `${__dirname}_backup`;
    /// const fullUrl = new URL("./foo.js", import.meta.url);
    /// ```
    ///
    /// ### See Also
    ///
    /// - If you want to disallow `__dirname` and `__filename` in ES modules, see [`noGlobalDirnameFilename`](https://biomejs.dev/linter/rules/no-global-dirname-filename/).
    NoPathConcat,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Disallow building file paths and URLs by joining strings to `__dirname`, `__filename`, or `import.meta` values.",
);

impl Rule for NoPathConcat {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noPathConcat", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noPathConcat", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
