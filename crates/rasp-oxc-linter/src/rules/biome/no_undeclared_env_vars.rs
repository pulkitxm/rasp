use oxc_macros::declare_oxc_lint;
use schemars::JsonSchema;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoUndeclaredEnvVars(BiomeRule);

#[expect(dead_code)]
#[derive(JsonSchema)]
#[schemars(rename_all = "camelCase")]
pub struct NoUndeclaredEnvVarsConfig {
    /// Regular expressions for variables that need no entry in turbo.json.
    allowed_env_vars: Option<Vec<String>>,
}

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow the use of undeclared environment variables.
    ///
    /// ### Why is this bad?
    ///
    /// In Turborepo projects, environment variables used in tasks must be declared
    /// in the `turbo.json(c)` configuration file to ensure proper caching behavior.
    /// Using undeclared environment variables can lead to incorrect cache hits
    /// and unpredictable build behavior.
    ///
    /// This rule checks for environment variable accesses in the following patterns:
    /// - `process.env.VAR_NAME` and `process.env["VAR_NAME"]`
    /// - `import.meta.env.VAR_NAME` and `import.meta.env["VAR_NAME"]`
    /// - `Bun.env.VAR_NAME` and `Bun.env["VAR_NAME"]`
    /// - `Deno.env.get("VAR_NAME")`
    ///
    /// It validates them against:
    /// 1. Environment variables declared in `turbo.json(c)` (`globalEnv`, `globalPassThroughEnv`, task-level `env`, and task-level `passThroughEnv`)
    /// 2. Environment variables specified in the rule's `allowedEnvVars` option
    /// 3. Default allowed variables (common system vars and framework-specific patterns)
    ///
    /// ## Default Allowed Variables
    ///
    /// The following environment variables are always allowed without explicit declaration:
    ///
    /// **System variables:**
    /// - `CI`, `HOME`, `PATH`, `PWD`, `SHELL`, `TZ`, `USER`
    ///
    /// **Node.js:**
    /// - `NODE_ENV`
    ///
    /// **Framework and provider-specific patterns (all variables matching these prefixes):**
    /// - `NEXT_PUBLIC_*` (Next.js)
    /// - `VITE_*` (Vite)
    /// - `REACT_APP_*` (Create React App)
    /// - `VUE_APP_*` (Vue CLI)
    /// - `NUXT_*` (Nuxt)
    /// - `GATSBY_*` (Gatsby)
    /// - `EXPO_PUBLIC_*` (Expo)
    /// - `VERCEL`, `VERCEL_*` (Vercel)
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// When `MY_VAR` is not declared in `turbo.json` or the allowed list:
    ///
    /// ```js
    /// const value = process.env.MY_VAR;
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// // NODE_ENV is always allowed
    /// const value = process.env.NODE_ENV;
    /// ```
    ///
    /// ### Options
    ///
    /// Use the options to specify additional environment variables that are not declared in `globalEnv`,
    /// `globalPassThroughEnv`, or task-level `env`/`passThroughEnv` in `turbo.json`.
    /// Supports regular expression patterns (anchors `^` and `$` are implicit).
    ///
    /// ```json
    /// {
    ///     "options": {
    ///         "allowedEnvVars": ["MY_APP_.*", "ACME_TOKEN"]
    ///     }
    /// }
    /// ```
    NoUndeclaredEnvVars,
    biome,
    nursery,
    config = NoUndeclaredEnvVarsConfig,
    version = "0.2.0",
    short_description = "Disallow the use of undeclared environment variables.",
);

impl Rule for NoUndeclaredEnvVars {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noUndeclaredEnvVars", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noUndeclaredEnvVars", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
