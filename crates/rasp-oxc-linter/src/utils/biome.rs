use camino::Utf8Path;
use oxc_diagnostics::OxcDiagnostic;
use oxc_span::Span;
use rasp_biome_rules::{
    Change, JsFileSource, Problem, check_options, is_script_of_node, problems, source_in_page,
    source_of,
};
use serde::de::Error;
use serde_json::{Map, Value};

use crate::{
    context::{ContextHost, LintContext},
    loader::HTML_EXTENSIONS,
};

const SCRIPTS: [&str; 8] = ["js", "cjs", "mjs", "jsx", "ts", "cts", "mts", "tsx"];

#[derive(Debug, Clone)]
pub struct BiomeRule(Box<Value>);

impl Default for BiomeRule {
    fn default() -> Self {
        Self(Box::new(Value::Object(Map::new())))
    }
}

impl BiomeRule {
    pub fn read(rule: &str, value: Value) -> Result<Self, serde_json::Error> {
        let options = match value {
            Value::Array(items) => items.into_iter().next().unwrap_or_default(),
            other => other,
        };
        if options.is_null() {
            return Ok(Self::default());
        }
        check_options(rule, &options).map_err(serde_json::Error::custom)?;
        Ok(Self(Box::new(options)))
    }

    pub fn reads(ctx: &ContextHost) -> bool {
        ctx.file_extension().and_then(std::ffi::OsStr::to_str).is_some_and(|extension| {
            SCRIPTS.contains(&extension) || HTML_EXTENSIONS.contains(&extension)
        })
    }

    pub fn run(&self, rule: &str, ctx: &LintContext) {
        let Some((path, source)) = biome_source(ctx) else {
            return;
        };
        self.run_as(rule, path, source, ctx);
    }

    pub fn run_as_script(&self, rule: &str, ctx: &LintContext) {
        let Some((path, source)) = biome_source(ctx) else {
            return;
        };
        let is_script = !ctx.module_record().has_module_syntax && is_script_of_node(path);
        let source = if is_script { source_in_page(false) } else { source };
        self.run_as(rule, path, source, ctx);
    }

    fn run_as(&self, rule: &str, path: &Utf8Path, source: JsFileSource, ctx: &LintContext) {
        let Ok(found) = problems(ctx.source_text(), source, path, rule, &self.0) else {
            return;
        };
        for problem in found {
            tell_biome_problem(problem, ctx);
        }
    }
}

pub fn biome_source<'c>(ctx: &'c LintContext) -> Option<(&'c Utf8Path, JsFileSource)> {
    let path = Utf8Path::from_path(ctx.file_path())?;
    let is_page = path.extension().is_some_and(|extension| HTML_EXTENSIONS.contains(&extension));
    let source =
        if is_page { source_in_page(ctx.source_type().is_module()) } else { source_of(path)? };
    Some((path, source))
}

pub fn tell_biome_problem(problem: Problem, ctx: &LintContext) {
    let Some(place) = span(problem.start, problem.end) else {
        return;
    };
    let diagnostic = OxcDiagnostic::warn(problem.message).with_label(place);
    let Some((change, place)) = problem.fix.and_then(placed) else {
        ctx.diagnostic(diagnostic);
        return;
    };
    if change.is_safe {
        ctx.diagnostic_with_fix(diagnostic, |fixer| fixer.replace(place, change.text));
    } else {
        ctx.diagnostic_with_suggestion(diagnostic, |fixer| fixer.replace(place, change.text));
    }
}

fn placed(change: Change) -> Option<(Change, Span)> {
    let place = span(change.start, change.end)?;
    Some((change, place))
}

fn span(start: usize, end: usize) -> Option<Span> {
    Some(Span::new(u32::try_from(start).ok()?, u32::try_from(end).ok()?))
}
