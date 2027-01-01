use oxc_macros::declare_oxc_lint;
use schemars::JsonSchema;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseExportType(BiomeRule);

#[expect(dead_code)]
#[derive(JsonSchema)]
pub struct UseExportTypeConfig {
    /// `auto`, `inlineType` or `separatedType`.
    style: Option<String>,
}

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Promotes the use of `export type` for types.
    ///
    /// ### Why is this bad?
    ///
    /// _TypeScript_ allows specifying a `type` keyword on an `export` to indicate that the `export` doesn't exist at runtime.
    /// This allows compilers to safely drop exports of types without looking for their definition.
    ///
    /// The rule ensures that all exports used only as a type use a type-only `export`.
    /// It also groups inline type exports into a grouped `export type`.
    ///
    /// If you use the TypeScript Compiler (TSC) to compile your code into JavaScript,
    /// then you can disable this rule, as TSC can remove exports only used as types.
    /// However, for consistency and compatibility with other compilers, you may want to enable this rule.
    /// In that case, it's recommended to enable TSC's [`verbatimModuleSyntax`](https://www.typescriptlang.org/tsconfig/#verbatimModuleSyntax).
    /// This configuration ensures that TSC preserves exports not marked with the `type` keyword.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```ts
    /// interface I {}
    /// export { I };
    /// ```
    ///
    /// ```ts
    /// type T = number;
    /// export { T };
    /// ```
    ///
    /// ```ts
    /// import type { T } from "./mod.js";
    /// export { T };
    /// ```
    ///
    /// ```ts
    /// export { type X, type Y };
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// class C {}
    /// function f() {}
    /// export { C, f };
    /// ```
    ///
    /// This rule checks only names declared in the current file. It does not report a type exported
    /// as a value in a re-export clause such as:
    ///
    /// ```ts
    /// export { TypeA } from "./mod.ts"
    /// ```
    ///
    /// ### Options
    ///
    /// ### `style`
    ///
    /// The `style` option allows enforcing a style for exporting types.
    /// The option supports three values:
    ///
    /// - `inlineType`: always use `export { type T }` instead of `export type { T }`
    /// - `separatedType`: always use `export type { T }` instead of `export { type T }`
    /// - `auto`: use `export type { T }` or `export { type T, V }` when values are exported alongside types (default)
    ///
    /// ```jsonc
    /// {
    ///     "options": {
    ///         "style": "inlineType"
    ///     }
    /// }
    /// ```
    ///
    /// ```ts
    /// import type { A } from "./mod.ts";
    /// export { A };
    /// ```
    ///
    /// ```ts
    /// import { A } from "./mod.ts";
    /// export type { A };
    /// ```
    ///
    /// ```jsonc
    /// {
    ///     "options": {
    ///         "style": "separatedType"
    ///     }
    /// }
    /// ```
    ///
    /// ```ts
    /// import type { A } from "./mod.ts";
    /// export { A };
    /// ```
    ///
    /// ```ts
    /// import { A, B } from "./mod.ts";
    /// export { type A, B };
    /// ```
    UseExportType,
    biome,
    nursery,
    fix,
    config = UseExportTypeConfig,
    version = "0.2.0",
    short_description = "Promotes the use of `export type` for types.",
);

impl Rule for UseExportType {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useExportType", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useExportType", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
