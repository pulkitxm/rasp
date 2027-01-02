use oxc_macros::declare_oxc_lint;
use rasp_biome_rules::{OrganizeImportsOptions, organized, organizer_options, unorganized};
use schemars::JsonSchema;
use serde::de::Error;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::{BiomeRule, biome_source, tell_biome_problem, tell_refused_by_biome},
};

#[derive(Debug, Default, Clone)]
pub struct OrganizeImports(Box<OrganizeImportsOptions>);

#[expect(dead_code)]
#[derive(JsonSchema)]
#[schemars(rename_all = "camelCase")]
pub struct OrganizeImportsConfig {
    /// The order of groups of sources, as in Biome.
    groups: Option<Vec<serde_json::Value>>,
    /// How names are sorted: `natural` or `lexicographic`.
    identifier_order: Option<String>,
    /// Sorts `import "module"` with the other imports.
    sort_bare_imports: Option<bool>,
}

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Reports imports and exports that are not organized, as Biome's `organizeImports` does:
    /// sources sorted by their distance, names in `{ }` sorted, statements of the same source
    /// merged, and a blank line after the imports. A side-effect import such as
    /// `import "./setup"` is never crossed.
    ///
    /// ### Why is this bad?
    ///
    /// Imports in one order are easier to read, and two branches that add an import
    /// conflict less often.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    /// ```js
    /// import b from "b";
    /// import { d, c } from "a";
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    /// ```js
    /// import { c, d } from "a";
    /// import b from "b";
    /// ```
    OrganizeImports,
    biome,
    nursery,
    fix,
    config = OrganizeImportsConfig,
    version = "0.2.0",
    short_description = "Require sorted and merged imports and exports.",
);

impl Rule for OrganizeImports {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        let options = match value {
            serde_json::Value::Array(items) => items.into_iter().next(),
            other => Some(other),
        };
        match options {
            None | Some(serde_json::Value::Null) => Ok(Self::default()),
            Some(options) => organizer_options(&options)
                .map(|options| Self(Box::new(options)))
                .map_err(serde_json::Error::custom),
        }
    }

    fn run_once(&self, ctx: &LintContext) {
        let text = ctx.source_text();
        let Some((path, source)) = biome_source(ctx) else {
            return;
        };
        let mut found = match unorganized(text, source, path, &self.0) {
            Ok(found) => found,
            Err(refused) => return tell_refused_by_biome(&refused, ctx),
        };
        if let Some(first) = found.first_mut() {
            first.fix = organized(text, source, path, &self.0).ok().flatten();
        }
        for problem in found {
            tell_biome_problem(problem, ctx);
        }
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        let text = ctx.source_text();
        BiomeRule::reads(ctx) && (text.contains("import") || text.contains("export"))
    }
}
