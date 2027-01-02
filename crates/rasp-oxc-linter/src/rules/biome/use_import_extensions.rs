use oxc_macros::declare_oxc_lint;
use schemars::JsonSchema;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseImportExtensions(BiomeRule);

#[expect(dead_code)]
#[derive(JsonSchema)]
#[schemars(rename_all = "camelCase")]
pub struct UseImportExtensionsConfig {
    /// Whether every added extension is `js`. The default is false.
    force_js_extensions: Option<bool>,
    /// The extension to write for an extension of a file.
    extension_mappings: Option<std::collections::BTreeMap<String, String>>,
}

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Enforce file extensions for relative imports.
    ///
    /// ### Why is this bad?
    ///
    /// Browsers, Deno, and Node.js do not natively support importing files
    /// without extensions from JavaScript modules. This rule enforces the use
    /// of file extensions for relative imports to make the code more
    /// consistent -- and correct.
    ///
    /// In some cases, tooling can also benefit from explicit file extensions,
    /// because they do not need to guess which file to resolve.
    ///
    /// The rule checks both static imports (`import ... from "..."`) as well as
    /// dynamic imports such as `import(...)` and `require(...)`.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// The following examples assume these imports will resolve to a file with
    /// an extension. Imports that don't resolve at all will not trigger a
    /// diagnostic.
    ///
    /// ```js
    /// import "./foo";
    /// ```
    /// ```js
    /// import "./foo/";
    /// ```
    /// ```js
    /// import "../";
    /// ```
    /// ```js
    /// import "../.";
    /// ```
    /// ```js
    /// import("./foo");
    /// ```
    /// ```js
    /// require("./foo");
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// import "biome";
    /// ```
    /// ```js
    /// import "./foo.js";
    /// ```
    /// ```js
    /// import "./bar/index.js";
    /// ```
    /// ```js
    /// import("./foo.js");
    /// ```
    /// ```js
    /// require("./foo.js");
    /// ```
    ///
    /// ### Options
    ///
    /// The rule provides the options described below.
    ///
    /// ### extensionMappings
    ///
    /// A map of file extensions to their suggested replacements. This allows you
    /// to specify custom mappings for import extensions. For example, you can
    /// map TypeScript imports to JavaScript extensions.
    ///
    /// This is useful if you are bundling your code to JavaScript into a package
    /// and want to make sure all imports of TypeScript files use the `.js` extension
    /// instead.
    ///
    /// If no mapping is found for a given extension, and the import is missing an extension,
    /// the rule will suggest using the actual extension of the resolved file.
    ///
    /// Default: `{}` (empty object)
    ///
    /// ```json
    /// {
    ///     "options": {
    ///         "extensionMappings": {
    ///             "ts": "js",
    ///             "tsx": "js"
    ///         }
    ///     }
    /// }
    /// ```
    ///
    /// ### forceJsExtensions
    ///
    /// Normally, this rule suggests to use the extension of the module that is
    /// found in your project. For instance, `.ts` or `.tsx` for a TypeScript
    /// file. If this option is set to `true`, the rule will always suggest to
    /// use `.js` regardless of the extension in your project.
    ///
    /// This is useful if you use the `"module": "node16"` setting when building
    /// your code with `tsc`.
    ///
    /// Default: `false`
    ///
    /// ```json
    /// {
    ///     "options": {
    ///         "forceJsExtensions": true
    ///     }
    /// }
    /// ```
    ///
    /// ### Editor Configuration
    ///
    /// If you use Visual Studio Code, you can ensure that it adds the file
    /// extension when automatically importing a variable by configuring
    /// `javascript.preferences.importModuleSpecifierEnding` and
    /// `typescript.preferences.importModuleSpecifierEnding`
    /// in your [settings](https://code.visualstudio.com/docs/getstarted/settings).
    UseImportExtensions,
    biome,
    nursery,
    fix,
    config = UseImportExtensionsConfig,
    version = "0.2.0",
    short_description = "Enforce file extensions for relative imports.",
);

impl Rule for UseImportExtensions {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useImportExtensions", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useImportExtensions", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
