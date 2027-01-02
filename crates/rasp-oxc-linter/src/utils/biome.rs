use std::{cell::RefCell, mem};

use camino::Utf8Path;
use oxc_ast::{AstKind, ast::Argument};
use oxc_diagnostics::OxcDiagnostic;
use oxc_span::Span;
use rasp_biome_rules::{
    Change, JsFileSource, NotParsed, Problem, check_options, problems, source_in_page, source_of,
};
use rustc_hash::FxHashMap;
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

    pub fn run(&self, rule: &'static str, ctx: &LintContext) {
        if gathers(rule, &self.0) {
            return;
        }
        for problem in problems_of(rule, &self.0, ctx) {
            if rule != DEPENDENCIES || !is_silenced_at_its_list(&problem, ctx) {
                tell_biome_problem(problem, ctx);
            }
        }
    }
}

const DEPENDENCIES: &str = "useExhaustiveDependencies";

fn is_silenced_at_its_list(problem: &Problem, ctx: &LintContext) -> bool {
    let Ok(at) = u32::try_from(problem.start) else {
        return false;
    };
    let hooks = ctx.nodes().iter().filter_map(|node| match node.kind() {
        AstKind::CallExpression(call) if call.span.contains_inclusive(Span::empty(at)) => {
            call.arguments.iter().find_map(|argument| match argument {
                Argument::ArrayExpression(list) => Some((call.span.size(), list.span)),
                _ => None,
            })
        }
        _ => None,
    });
    hooks.min_by_key(|(size, _)| *size).is_some_and(|(_, list)| {
        ctx.disable_directives().contains("use-exhaustive-dependencies", list)
    })
}

type Found = FxHashMap<&'static str, Vec<Problem>>;

#[derive(Default)]
enum Together {
    #[default]
    Apart,
    Gathering(Vec<(&'static str, Value)>),
    Gathered(Vec<(&'static str, Value)>),
    Found(Result<Found, NotParsed>),
}

thread_local! {
    static TOGETHER: RefCell<Together> = const { RefCell::new(Together::Apart) };
}

pub fn gather_biome_rules(run_each: impl FnOnce()) {
    TOGETHER.set(Together::Gathering(Vec::new()));
    run_each();
    TOGETHER.with_borrow_mut(|together| {
        if let Together::Gathering(asked) = together {
            *together = Together::Gathered(mem::take(asked));
        }
    });
}

pub fn run_biome_rules_apart() {
    TOGETHER.set(Together::Apart);
}

fn gathers(rule: &'static str, options: &Value) -> bool {
    TOGETHER.with_borrow_mut(|together| {
        let Together::Gathering(asked) = together else {
            return false;
        };
        asked.push((rule, options.clone()));
        true
    })
}

fn problems_of(rule: &'static str, options: &Value, ctx: &LintContext) -> Vec<Problem> {
    let Some((path, source)) = biome_source(ctx) else {
        return Vec::new();
    };
    let find = |asked: &[_]| problems(ctx.source_text(), source, path, asked);
    TOGETHER.with_borrow_mut(|together| {
        if let Together::Gathered(asked) = together {
            *together = Together::Found(find(asked));
        }
        let found = match together {
            Together::Found(found) => {
                found.as_ref().ok().and_then(|found| found.get(rule)).cloned()
            }
            _ => find(&[(rule, options.clone())]).ok().and_then(|mut found| found.remove(rule)),
        };
        found.unwrap_or_default()
    })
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
