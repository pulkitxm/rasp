use indexmap::IndexMap;

use crate::config::Config;
use crate::directive::{Directive, Registry, directives};
use crate::file::SourceFile;
use crate::kind::Kind;
use crate::source::RubyStr;

const START: i64 = i64::MIN;
const FOREVER: i64 = i64::MAX;
const DIRECTIVE_COP: &str = "Style/DisableCopsWithinSourceCodeDirective";

#[derive(Clone, Copy, Debug)]
pub struct DisabledRange<'a> {
    pub first: i64,
    pub last: i64,
    pub directive: Option<Directive<'a>>,
}

#[derive(Clone, Debug, Default)]
struct Analysis<'a> {
    ranges: Vec<DisabledRange<'a>>,
    start: Option<(i64, Option<Directive<'a>>)>,
}

impl Analysis<'_> {
    fn close(&mut self, line: i64) {
        if let Some((first, directive)) = self.start
            && line >= first
        {
            self.ranges.push(DisabledRange {
                first,
                last: line,
                directive,
            });
        }
    }
}

type Analyses<'a> = IndexMap<String, Analysis<'a>>;

#[derive(Debug, Default)]
pub struct CommentConfig<'a> {
    pub ranges: IndexMap<String, Vec<DisabledRange<'a>>>,
    pub detached: Vec<Directive<'a>>,
    pub opt_in: Vec<String>,
    pub directives: Vec<Directive<'a>>,
}

fn signed(line: usize) -> i64 {
    i64::try_from(line).unwrap_or(FOREVER)
}

fn expand(registry: &dyn Registry, name: &str) -> Vec<String> {
    if registry.is_department(name) {
        registry
            .names_for_department(name)
            .into_iter()
            .map(str::to_owned)
            .collect()
    } else {
        vec![registry.qualified_cop_name(name)]
    }
}

#[must_use]
pub fn statement_scope_after(file: &SourceFile<'_>, line: usize) -> Option<(usize, usize)> {
    if !file.is_comment_only_line(line) {
        return None;
    }
    let mut code = line + 1;
    loop {
        if code > file.line_count() {
            return None;
        }
        if !file.is_comment_only_line(code) {
            break;
        }
        if file.line(code).is_blank() {
            return None;
        }
        code += 1;
    }
    let statement = file.root.and_then(|root| {
        let mut best = None;
        for node in root.each_node() {
            if node.expr().is_some() && node.first_line() == code && !node.is(Kind::Begin) {
                let last = node.last_line();
                if best.is_none_or(|(line, _)| last > line) {
                    best = Some((last, node));
                }
            }
        }
        best.map(|(_, node)| node)
    });
    let last = statement.map_or(code, |statement| {
        statement
            .each_node()
            .filter(|node| node.expr().is_some())
            .map(|node| {
                node.loc(crate::ast::LocKey::HeredocEnd)
                    .map_or_else(|| node.last_line(), crate::source::Range::line)
            })
            .max()
            .unwrap_or(code)
    });
    Some((code, last))
}

struct Walk<'a, 'r> {
    registry: &'r dyn Registry,
    analyses: Analyses<'a>,
    stack: Vec<Analyses<'a>>,
}

impl<'a> Walk<'a, '_> {
    fn push(&mut self, directive: Directive<'a>, at: i64) {
        self.stack.push(self.analyses.clone());
        for (sign, name) in directive.signed_args() {
            for cop in expand(self.registry, name) {
                let analysis = self.analyses.entry(cop).or_default();
                match (sign, analysis.start) {
                    ('-', None) => analysis.start = Some((at, Some(directive))),
                    ('+', Some(_)) => {
                        analysis.close(at);
                        analysis.start = None;
                    }
                    _ => {}
                }
            }
        }
    }

    fn pop(&mut self, at: i64) {
        let Some(saved) = self.stack.pop() else {
            return;
        };
        for (cop, analysis) in &mut self.analyses {
            analysis.close(at - 1);
            analysis.start = saved
                .get(cop)
                .and_then(|old| old.start)
                .map(|(_, directive)| (at, directive));
        }
    }

    fn targets(&self, directive: Directive<'a>) -> Vec<(char, String)> {
        if directive.is_next() {
            return directive
                .signed_args()
                .into_iter()
                .flat_map(|(sign, name)| {
                    expand(self.registry, name)
                        .into_iter()
                        .map(move |cop| (sign, cop))
                })
                .collect();
        }
        let sign = if directive.is_disable_next() {
            '-'
        } else {
            '+'
        };
        directive
            .cop_names(self.registry)
            .into_iter()
            .map(|name| (sign, self.registry.qualified_cop_name(&name)))
            .collect()
    }

    fn next(&mut self, directive: Directive<'a>, (first, last): (i64, i64)) {
        for (sign, cop) in self.targets(directive) {
            let analysis = self.analyses.entry(cop).or_default();
            if sign == '-' {
                analysis.ranges.push(DisabledRange {
                    first,
                    last,
                    directive: Some(directive),
                });
            } else if let Some((_, start)) = analysis.start {
                analysis.close(first - 1);
                analysis.start = Some((last + 1, start));
            }
        }
    }

    fn plain(&mut self, directive: Directive<'a>, at: i64, is_line_only: bool) {
        for name in directive.cop_names(self.registry) {
            let analysis = self
                .analyses
                .entry(self.registry.qualified_cop_name(&name))
                .or_default();
            let start = directive.is_disabled().then_some((at, Some(directive)));
            if !is_line_only {
                analysis.close(at);
                analysis.start = start;
            } else if start.is_some() {
                analysis.ranges.push(DisabledRange {
                    first: at,
                    last: at,
                    directive: Some(directive),
                });
            }
        }
    }
}

impl<'a> CommentConfig<'a> {
    #[must_use]
    pub fn new(
        file: &SourceFile<'a>,
        registry: &dyn Registry,
        disabled: &dyn Fn() -> Vec<&'static str>,
        config: &Config,
    ) -> Self {
        let all: Vec<_> = directives(file)
            .into_iter()
            .filter(|d| d.mode.is_some() || d.cops.is_some())
            .collect();
        if all.is_empty() {
            return Self::default();
        }
        let mut detached = Vec::new();
        let mut opt_in: Vec<String> = Vec::new();
        let analyses = disabled()
            .into_iter()
            .map(|name| {
                let start = Some((START, None));
                let ranges = Vec::new();
                (name.to_owned(), Analysis { ranges, start })
            })
            .collect();
        let mut walk = Walk {
            registry,
            analyses,
            stack: Vec::new(),
        };
        for &directive in &all {
            opt_in.extend(opted_in(&directive, registry));
            let line = directive.line();
            let at = signed(line);
            if directive.is_push() {
                walk.push(directive, at);
            } else if directive.is_pop() {
                walk.pop(at);
            } else if directive.is_disable_next()
                || directive.is_next()
                || directive.is_enable_next()
            {
                match statement_scope_after(file, line) {
                    Some((first, last)) => walk.next(directive, (signed(first), signed(last))),
                    None => detached.push(directive),
                }
            } else {
                let is_line_only = !file.is_comment_only_line(line) || directive.is_single_line();
                walk.plain(directive, at, is_line_only);
            }
        }
        let mut analyses = walk.analyses;
        if config.for_cop(DIRECTIVE_COP).bool("Enabled") == Some(true) {
            _ = analyses.shift_remove(DIRECTIVE_COP);
        }
        Self {
            ranges: analyses
                .into_iter()
                .map(|(cop, mut analysis)| {
                    analysis.close(FOREVER);
                    (cop, analysis.ranges)
                })
                .collect(),
            detached,
            opt_in,
            directives: all,
        }
    }

    #[must_use]
    pub fn is_enabled_at(&self, cop: &str, first: usize, last: usize) -> bool {
        self.ranges.get(cop).is_none_or(|ranges| {
            !ranges
                .iter()
                .any(|range| range.last >= signed(first) && range.first <= signed(last))
        })
    }
}

fn opted_in(directive: &Directive<'_>, registry: &dyn Registry) -> Vec<String> {
    if directive.is_push() || directive.is_next() {
        directive
            .signed_args()
            .into_iter()
            .filter(|(sign, _)| *sign == '+')
            .flat_map(|(_, name)| expand(registry, name))
            .collect()
    } else if !directive.is_enabled() || directive.is_all_cops() {
        Vec::new()
    } else if directive.is_enable_next() {
        directive.cop_names(registry)
    } else {
        directive
            .raw_cop_names()
            .into_iter()
            .map(str::to_owned)
            .collect()
    }
}
