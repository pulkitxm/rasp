use std::collections::BTreeMap;

use crate::directive::{Directive, Registry, directives};
use crate::file::SourceFile;
use crate::kind::Kind;
use crate::source::RubyStr;

const START: i64 = i64::MIN;
const FOREVER: i64 = i64::MAX;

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

type Analyses<'a> = BTreeMap<String, Analysis<'a>>;

#[derive(Debug, Default)]
pub struct CommentConfig<'a> {
    pub ranges: BTreeMap<String, Vec<DisabledRange<'a>>>,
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

impl<'a> CommentConfig<'a> {
    #[must_use]
    pub fn new(
        file: &SourceFile<'a>,
        registry: &dyn Registry,
        disabled: &dyn Fn() -> Vec<&'static str>,
        directive_cop_forced: bool,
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
        let mut stack: Vec<Analyses<'a>> = Vec::new();
        let mut analyses: Analyses<'a> = disabled()
            .into_iter()
            .map(|name| {
                (
                    name.to_owned(),
                    Analysis {
                        ranges: Vec::new(),
                        start: Some((START, None)),
                    },
                )
            })
            .collect();
        for directive in &all {
            opt_in.extend(opted_in(directive, registry));
            let line = directive.line();
            let at = signed(line);
            if directive.is_push() {
                stack.push(analyses.clone());
                for (sign, name) in directive.signed_args() {
                    for cop in expand(registry, name) {
                        let analysis = analyses.entry(cop).or_default();
                        if sign == '-' && analysis.start.is_none() {
                            analysis.start = Some((at, Some(*directive)));
                        } else if sign == '+' && analysis.start.is_some() {
                            analysis.close(at);
                            analysis.start = None;
                        }
                    }
                }
            } else if directive.is_pop() {
                if let Some(saved) = stack.pop() {
                    for (cop, analysis) in &mut analyses {
                        analysis.close(at - 1);
                        analysis.start = saved
                            .get(cop)
                            .and_then(|old| old.start)
                            .map(|(_, directive)| (at, directive));
                    }
                }
            } else if directive.is_disable_next()
                || directive.is_next()
                || directive.is_enable_next()
            {
                let Some((first, last)) = statement_scope_after(file, line) else {
                    detached.push(*directive);
                    continue;
                };
                let (first, last) = (signed(first), signed(last));
                let targets: Vec<(char, String)> = if directive.is_next() {
                    directive
                        .signed_args()
                        .into_iter()
                        .flat_map(|(sign, name)| {
                            expand(registry, name)
                                .into_iter()
                                .map(move |cop| (sign, cop))
                        })
                        .collect()
                } else {
                    let sign = if directive.is_disable_next() {
                        '-'
                    } else {
                        '+'
                    };
                    directive
                        .cop_names(registry)
                        .into_iter()
                        .map(|name| (sign, registry.qualified_cop_name(&name)))
                        .collect()
                };
                for (sign, cop) in targets {
                    let analysis = analyses.entry(cop).or_default();
                    if sign == '-' {
                        analysis.ranges.push(DisabledRange {
                            first,
                            last,
                            directive: Some(*directive),
                        });
                    } else if let Some((_, start)) = analysis.start {
                        analysis.close(first - 1);
                        analysis.start = Some((last + 1, start));
                    }
                }
            } else {
                for name in directive.cop_names(registry) {
                    let analysis = analyses
                        .entry(registry.qualified_cop_name(&name))
                        .or_default();
                    if !file.is_comment_only_line(line) || directive.is_single_line() {
                        if directive.is_disabled() {
                            analysis.ranges.push(DisabledRange {
                                first: at,
                                last: at,
                                directive: Some(*directive),
                            });
                        }
                    } else {
                        analysis.close(at);
                        analysis.start = directive.is_disabled().then_some((at, Some(*directive)));
                    }
                }
            }
        }
        if directive_cop_forced {
            analyses.remove("Style/DisableCopsWithinSourceCodeDirective");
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
