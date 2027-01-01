use camino::Utf8Path;
use oxc_diagnostics::OxcDiagnostic;
use oxc_macros::declare_oxc_lint;
use oxc_span::Span;
use rasp_biome_organizer::{JsFileSource, OrganizeImportsOptions, organized, unorganized};
use schemars::JsonSchema;

use crate::{context::LintContext, rule::Rule};

const SCRIPTS: [&str; 8] = ["js", "cjs", "mjs", "jsx", "ts", "cts", "mts", "tsx"];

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
    oxc,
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
            Some(options) => serde_json::from_value(options).map(Box::new).map(Self),
        }
    }

    fn run_once(&self, ctx: &LintContext) {
        let text = ctx.source_text();
        let Some(path) = Utf8Path::from_path(ctx.file_path()) else {
            return;
        };
        let Ok(source) = JsFileSource::try_from(path) else {
            return;
        };
        let Ok(found) = unorganized(text, source, path, &self.0) else {
            return;
        };
        let mut change = if found.is_empty() {
            None
        } else {
            organized(text, source, path, &self.0)
                .ok()
                .and_then(|after| changed(text, &after))
        };
        for item in found {
            let (Ok(start), Ok(end)) = (u32::try_from(item.start), u32::try_from(item.end)) else {
                continue;
            };
            let diagnostic = OxcDiagnostic::warn(item.message).with_label(Span::new(start, end));
            match change.take() {
                Some((span, text)) => {
                    ctx.diagnostic_with_fix(diagnostic, |fixer| fixer.replace(span, text));
                }
                None => ctx.diagnostic(diagnostic),
            }
        }
    }

    fn should_run(&self, ctx: &crate::context::ContextHost) -> bool {
        let is_script = ctx
            .file_extension()
            .and_then(std::ffi::OsStr::to_str)
            .is_some_and(|extension| SCRIPTS.contains(&extension));
        let text = ctx.source_text();
        is_script && (text.contains("import") || text.contains("export"))
    }
}

fn changed(before: &str, after: &str) -> Option<(Span, String)> {
    let same = |(a, b): &(char, char)| a == b;
    let start: usize = before
        .chars()
        .zip(after.chars())
        .take_while(same)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let (old, new) = (before.get(start..)?, after.get(start..)?);
    let end: usize = old
        .chars()
        .rev()
        .zip(new.chars().rev())
        .take_while(same)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let old = old.get(..old.len() - end)?;
    let new = new.get(..new.len() - end)?;
    if old.is_empty() && new.is_empty() {
        return None;
    }
    let start = u32::try_from(start).ok()?;
    let length = u32::try_from(old.len()).ok()?;
    Some((Span::sized(start, length), new.to_owned()))
}
