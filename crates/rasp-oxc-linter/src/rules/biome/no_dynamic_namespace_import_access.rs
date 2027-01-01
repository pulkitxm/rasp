use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoDynamicNamespaceImportAccess(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow accessing namespace imports dynamically.
    ///
    /// ### Why is this bad?
    ///
    /// Accessing namespace imports dynamically can prevent efficient tree shaking and increase bundle size.
    /// This happens because the bundler cannot determine which parts of the namespace are used at compile time,
    /// so it must include the entire namespace in the bundle.
    ///
    /// Instead, consider using named imports or if that is not possible
    /// access the namespaced import properties statically.
    ///
    /// If you want to completely disallow namespace imports, consider using the [noNamespaceImport](https://biomejs.dev/linter/rules/no-namespace-import/) rule.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// import * as foo from "foo"
    /// foo["bar"]
    /// ```
    ///
    /// ```js
    /// import * as foo from "foo"
    /// const key = "bar"
    /// foo[key]
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// import * as foo from "foo"
    /// foo.bar
    /// ```
    ///
    /// ```js
    /// import { bar } from "foo"
    /// bar
    /// ```
    ///
    /// ```js
    /// import messages from "i18n"
    /// const knownMessagesMap = {
    ///  hello: messages.hello,
    ///  goodbye: messages.goodbye
    /// }
    ///
    /// const dynamicKey = "hello"
    /// knownMessagesMap[dynamicKey]
    /// ```
    NoDynamicNamespaceImportAccess,
    biome,
    nursery,
    version = "0.2.0",
    short_description = "Disallow accessing namespace imports dynamically.",
);

impl Rule for NoDynamicNamespaceImportAccess {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noDynamicNamespaceImportAccess", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noDynamicNamespaceImportAccess", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
