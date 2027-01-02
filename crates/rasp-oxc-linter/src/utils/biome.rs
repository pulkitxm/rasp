use std::{cell::RefCell, mem, path::Path, sync::OnceLock};

use camino::Utf8Path;
use cow_utils::CowUtils;
use oxc_ast::{
    AstKind,
    ast::{Argument, ConditionalExpression, Expression},
};
use oxc_diagnostics::OxcDiagnostic;
use oxc_span::{GetSpan, Span};
use rasp_biome_rules::{
    Answer, Change, JsFileSource, NotParsed, Part, Problem, check_options, problems,
    source_in_component, source_in_page, source_of,
};
use serde::de::Error;
use serde_json::{Map, Value};

use crate::{
    context::{ContextHost, LintContext},
    frameworks::FrameworkOptions,
    loader::is_partial,
};

static ON_REFUSED_BY_BIOME: OnceLock<fn(&Path, usize, &str)> = OnceLock::new();

pub fn on_refused_by_biome(hook: fn(&Path, usize, &str)) {
    _ = ON_REFUSED_BY_BIOME.set(hook);
}

pub fn tell_refused_by_biome(refused: &NotParsed, ctx: &LintContext) {
    if let Some(hook) = ON_REFUSED_BY_BIOME.get() {
        hook(ctx.file_path(), ctx.start_of_script() + refused.start, &refused.reason);
    }
}

const FEWEST_ARROWS: usize = 12;
const MOST_READ_AGAIN: u64 = 32 << 20;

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
        ctx.file_extension().is_none_or(|extension| {
            extension.to_str().is_some_and(|extension| {
                is_partial(extension)
                    || SCRIPTS.iter().any(|known| known.eq_ignore_ascii_case(extension))
            })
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

#[derive(Default)]
enum Together {
    #[default]
    Apart,
    Gathering(Vec<(&'static str, Value)>),
    Gathered(Vec<(&'static str, Value)>),
    Found(Answer),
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
        let alone;
        let Answer { found, refused } = if let Together::Found(answer) = together {
            answer
        } else {
            alone = find(&[(rule, options.clone())]);
            &alone
        };
        if let Some(refused) = refused {
            tell_refused_by_biome(refused, ctx);
        }
        found.get(rule).cloned().unwrap_or_default()
    })
}

fn source_of_any(path: &Utf8Path) -> Option<JsFileSource> {
    source_of(path).or_else(|| source_of(Utf8Path::new(&path.as_str().cow_to_ascii_lowercase())))
}

fn source_of_part(extension: &str, ctx: &LintContext) -> JsFileSource {
    let is = |known: &str| extension.eq_ignore_ascii_case(known);
    let kind = *ctx.source_type();
    let part = if is("vue") {
        Part::Vue { setup: ctx.frameworks_options() == FrameworkOptions::VueSetup }
    } else if is("svelte") {
        Part::Svelte
    } else if is("astro") && ctx.is_behind("---") {
        Part::Frontmatter
    } else if is("astro") {
        Part::Script
    } else {
        return source_in_page(kind.is_module());
    };
    source_in_component(part, kind.is_typescript(), kind.is_jsx())
}

pub fn biome_source<'c>(ctx: &'c LintContext) -> Option<(&'c Utf8Path, JsFileSource)> {
    let path = Utf8Path::from_path(ctx.file_path())?;
    let source = match path.extension() {
        None => source_of(Utf8Path::new("a.js"))?,
        Some(extension) if is_partial(extension) => source_of_part(extension, ctx),
        Some(_) => source_of_any(path)?,
    };
    if let Some(refused) = ctx.not_for_biome(|| read_again_too_often(ctx)) {
        tell_refused_by_biome(refused, ctx);
        return None;
    }
    Some((path, source))
}

fn read_again_too_often(ctx: &LintContext) -> Option<NotParsed> {
    if ctx.source_text().match_indices("=>").take(FEWEST_ARROWS).count() < FEWEST_ARROWS {
        return None;
    }
    let mut open: Vec<Span> = Vec::new();
    let mut read_again = 0_u64;
    for node in ctx.nodes() {
        let AstKind::ConditionalExpression(choice) = node.kind() else {
            continue;
        };
        let Some(arrow) = arrow_that_biome_reads_twice(choice, ctx) else {
            continue;
        };
        while open.last().is_some_and(|outer| outer.end <= choice.span.start) {
            _ = open.pop();
        }
        open.push(Span::new(choice.span.start, arrow.end));
        let times = u32::try_from(open.len()).ok().and_then(|depth| 1_u64.checked_shl(depth));
        let length = u64::from(arrow.end - arrow.start);
        read_again = read_again.saturating_add(length.saturating_mul(times.unwrap_or(u64::MAX)));
        if read_again > MOST_READ_AGAIN {
            return open.first().map(|outer| NotParsed {
                start: outer.start as usize,
                reason: "`a ? (b) : c => d` is nested too deeply to be read in time".to_owned(),
            });
        }
    }
    None
}

fn arrow_that_biome_reads_twice(choice: &ConditionalExpression, ctx: &LintContext) -> Option<Span> {
    let Expression::ArrowFunctionExpression(arrow) = &choice.alternate else {
        return None;
    };
    let first = ctx.source_range(choice.consequent.span());
    let is_read_as_an_arrow =
        first.starts_with('(') || first.starts_with('<') || first.starts_with("async");
    is_read_as_an_arrow.then_some(arrow.span)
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
