use oxc_macros::declare_oxc_lint;
use schemars::JsonSchema;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoUndeclaredDependencies(BiomeRule);

#[expect(dead_code)]
#[derive(JsonSchema)]
pub struct NoUndeclaredDependenciesConfig {
    /// Whether `devDependencies` may be imported: true, false, or the globs of the files that may. The default is true.
    #[schemars(rename = "devDependencies")]
    dev: Option<DependencyAvailability>,
    /// Whether `peerDependencies` may be imported: true, false, or the globs of the files that may. The default is true.
    #[schemars(rename = "peerDependencies")]
    peer: Option<DependencyAvailability>,
    /// Whether `optionalDependencies` may be imported: true, false, or the globs of the files that may. The default is true.
    #[schemars(rename = "optionalDependencies")]
    optional: Option<DependencyAvailability>,
    /// Whether `bundleDependencies` may be imported: true, false, or the globs of the files that may. The default is true.
    #[schemars(rename = "bundleDependencies")]
    bundle: Option<DependencyAvailability>,
}

#[expect(dead_code)]
#[derive(JsonSchema)]
#[schemars(untagged)]
enum DependencyAvailability {
    Everywhere(bool),
    In(Vec<String>),
}

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow the use of dependencies that aren't specified in the `package.json`.
    ///
    /// ### Why is this bad?
    ///
    /// Indirect dependencies will trigger the rule because they aren't declared in the `package.json`.
    /// This means that if the package `@org/foo` has a dependency on `lodash`, and then you use
    /// `import "lodash"` somewhere in your project, the rule will trigger a diagnostic for this import.
    ///
    /// The rule is meant to catch those dependencies that aren't declared inside the closest `package.json`, and
    /// isn't meant to detect dependencies declared in other manifest files, e.g. the root `package.json` in a monorepo setting.
    ///
    /// The rule ignores imports that are not valid package names.
    /// This includes internal imports that start with `#` and `@/` and imports with a protocol such as `node:`, `bun:`, `jsr:`, `https:`.
    ///
    /// To ensure that Visual Studio Code uses relative imports when it automatically imports a variable,
    /// you may set [`javascript.preferences.importModuleSpecifier` and `typescript.preferences.importModuleSpecifier`](https://code.visualstudio.com/docs/getstarted/settings) to `relative`.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```json
    /// {
    ///   "dependencies": {}
    /// }
    /// ```
    ///
    /// ```js
    /// import "vite";
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```json
    /// {
    ///   "dependencies": {
    ///     "vite": "*"
    ///   }
    /// }
    /// ```
    ///
    /// ```js
    /// import "vite"; // package is correctly declared
    ///
    /// import assert from "node:assert"; // Node imports don't need declaration
    ///
    /// import { A } from "./local.js"; // relative imports don't trigger the rule
    /// import { B } from "#alias"; // same goes for aliases
    /// ```
    ///
    /// ### Options
    ///
    /// This rule supports the following options:
    /// - `devDependencies`: If set to `false`, then the rule will show an error when `devDependencies` are imported. Defaults to `true`.
    /// - `peerDependencies`: If set to `false`, then the rule will show an error when `peerDependencies` are imported. Defaults to `true`.
    /// - `optionalDependencies`: If set to `false`, then the rule will show an error when `optionalDependencies` are imported. Defaults to `true`.
    /// - `bundleDependencies`: If set to `false`, then the rule will show an error when `bundleDependencies` are imported. Defaults to `true`.
    ///
    /// You can set the options like this:
    ///
    /// ```json
    /// {
    ///   "options": {
    ///     "devDependencies": false,
    ///     "peerDependencies": false,
    ///     "optionalDependencies": false,
    ///     "bundleDependencies": false
    ///   }
    /// }
    /// ```
    ///
    /// You can also use an array of globs instead of literal booleans.
    /// When using an array of globs, the setting will be set to `true` (no errors reported)
    /// if the name of the file being linted (i.e. not the imported file/module) matches a single glob
    /// in the array, and `false` otherwise.
    ///
    /// ### Example using the `devDependencies` option
    ///
    /// In this example, only test files can use dependencies in the `devDependencies` section.
    /// `dependencies`, `peerDependencies`, `optionalDependencies` and `bundleDependencies` are always available.
    ///
    /// ```json
    /// {
    ///   "options": {
    ///     "devDependencies": ["**/tests/*.test.js", "**/tests/*.spec.js"]
    ///   }
    /// }
    /// ```
    ///
    /// ```json
    /// {
    ///   "devDependencies": {
    ///     "vite": "*"
    ///   }
    /// }
    /// ```
    ///
    /// ```js
    /// // cannot import from a non-test file
    /// import "vite";
    /// ```
    ///
    /// ```js
    /// // this works, because the file matches a glob from the options
    /// import "vite";
    /// ```
    NoUndeclaredDependencies,
    biome,
    nursery,
    config = NoUndeclaredDependenciesConfig,
    version = "0.2.0",
    short_description =
        "Disallow the use of dependencies that aren't specified in the `package.json`.",
);

impl Rule for NoUndeclaredDependencies {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noUndeclaredDependencies", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noUndeclaredDependencies", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
