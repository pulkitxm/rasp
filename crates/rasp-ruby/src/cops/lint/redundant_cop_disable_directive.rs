use std::collections::{BTreeMap, BTreeSet};

use rustc_hash::FxHashMap;

use crate::comment_config::DisabledRange;
use crate::config::similar;
use crate::cop::{CopDef, Cx, Offense};
use crate::cops::Cops;
use crate::cops::lint::cop_directive_syntax::may_be_provided;
use crate::directive::{Directive, Registry};
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr, is_space};
use crate::util::{Side, Space, signed, with_surrounding_comma, with_surrounding_space};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    ..CopDef::new("Lint/RedundantCopDisableDirective")
};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Redundant {
    All,
    Department(String),
    Cop(String),
}

impl Redundant {
    fn name(&self) -> &str {
        match self {
            Self::All => "all",
            Self::Department(name) | Self::Cop(name) => name,
        }
    }

    fn sort_key(&self) -> String {
        match self {
            Self::Department(name) => format!("DEPARTMENT{name}"),
            _ => self.name().to_owned(),
        }
    }

    fn is_unknown(&self, registry: &Cops) -> bool {
        matches!(self, Self::Cop(name) if name != "all" && !registry.contains(name))
    }

    fn describe(&self, registry: &Cops) -> String {
        match self {
            Self::All => "all cops".to_owned(),
            Self::Department(name) => format!("`{name}` department"),
            Self::Cop(name) if name == "all" => "all cops".to_owned(),
            Self::Cop(name) if !self.is_unknown(registry) => format!("`{name}`"),
            Self::Cop(name) => match similar_name(name, registry) {
                Some(similar) => format!("`{name}` (did you mean `{similar}`?)"),
                None => format!("`{name}` (unknown cop)"),
            },
        }
    }
}

fn similar_name(name: &str, registry: &Cops) -> Option<String> {
    let base = format!("/{}", name.rsplit('/').next().unwrap_or(name));
    let names = registry.names();
    names
        .iter()
        .find(|cop| cop.ends_with(&base))
        .map(|&cop| cop.to_owned())
        .or_else(|| similar::corrections(name, names).into_iter().next())
}

const fn follows(range: &DisabledRange<'_>, next: &DisabledRange<'_>) -> bool {
    range.last == next.first
}

fn is_in_department(cx: &Cx<'_>, directive: &Directive<'_>, cop: &str) -> bool {
    directive.is_in_department(cop, cx.all.registry())
}

fn repeats(cx: &Cx<'_>, range: &DisabledRange<'_>, cop: &str) -> bool {
    range.directive.is_some_and(|directive| {
        !is_unchecked(&directive)
            && !directive.is_disabled_all()
            && !is_in_department(cx, &directive, cop)
    })
}

fn chain_ends(cx: &Cx<'_>, cop: &str, ranges: &[DisabledRange<'_>]) -> Vec<usize> {
    let mut ends: Vec<usize> = (0..ranges.len()).collect();
    for index in (1..ranges.len()).rev() {
        if follows(&ranges[index - 1], &ranges[index]) && repeats(cx, &ranges[index], cop) {
            ends[index - 1] = ends[index];
        }
    }
    ends
}

fn reaches(ranges: &[DisabledRange<'_>]) -> Vec<(i64, i64)> {
    let mut reaches: Vec<_> = ranges.iter().map(|own| (own.first, own.last)).collect();
    reaches.sort_unstable();
    for index in 1..reaches.len() {
        reaches[index].1 = reaches[index].1.max(reaches[index - 1].1);
    }
    reaches
}

struct Check<'c, 'a> {
    cx: &'c Cx<'a>,
    offenses: BTreeMap<&'c str, Vec<(i64, i64)>>,
    except: &'c [&'c str],
    own: Option<Vec<(i64, i64)>>,
    indexes: FxHashMap<usize, usize>,
    found: Vec<(Directive<'a>, BTreeSet<Redundant>)>,
}

impl<'a> Check<'_, 'a> {
    fn note(&mut self, directive: Directive<'a>, redundant: Redundant) {
        if redundant.is_unknown(self.cx.all.registry())
            && may_be_provided(self.cx, redundant.name())
        {
            return;
        }
        let begin = directive.comment.range.begin_pos();
        let index = *self.indexes.entry(begin).or_insert(self.found.len());
        if let Some((_, cops)) = self.found.get_mut(index) {
            cops.insert(redundant);
        } else {
            self.found.push((directive, BTreeSet::from([redundant])));
        }
    }

    fn is_clean(&self, first: i64, last: i64, of: impl Fn(&str) -> bool) -> bool {
        !self.offenses.iter().any(|(cop, lines)| {
            let reached = lines.partition_point(|(line, _)| *line <= last);
            of(cop) && reached > 0 && lines[reached - 1].1 >= first
        })
    }

    fn is_skipped(&self, cop: &str) -> bool {
        let is_known = self.cx.all.registry().contains(cop);
        let is_pending = || {
            self.cx.all.for_cop(cop).str("Enabled") == Some("pending")
                && !self.cx.all.status(cop).is_true()
        };
        let excepted = |name: &&str| {
            *name == cop
                || cop
                    .rsplit_once('/')
                    .is_some_and(|(department, _)| department == *name)
        };
        is_known && (is_pending() || self.cx.all.disabled_by_preview(cop))
            || self.except.iter().any(excepted)
    }

    fn is_ignored(&self, range: &DisabledRange<'a>) -> bool {
        range.first == i64::MIN
            || self
                .own
                .as_ref()
                .map_or(range.first == 0 && range.last == 0, |own| {
                    let before = own.partition_point(|(first, _)| *first <= range.first);
                    before > 0 && range.last <= own[before - 1].1
                })
    }

    fn redundant_department(&self, cop: &str, first: i64, last: i64) -> Option<Redundant> {
        let department = cop.split('/').next().unwrap_or(cop);
        let inside = |name: &&str| {
            name.strip_prefix(department)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        };
        (!self.except.iter().any(inside)
            && self.is_clean(first, last, |name| name.starts_with(department)))
        .then(|| Redundant::Department(department.to_owned()))
    }

    fn redundant_range(
        &self,
        cop: &str,
        directive: &Directive<'a>,
        range: &DisabledRange<'a>,
        next: Option<&DisabledRange<'a>>,
        last: &DisabledRange<'a>,
    ) -> Option<Redundant> {
        if directive.is_disabled_all() {
            let is_last = next.is_none_or(|next| !follows(range, next));
            return (self.except.is_empty()
                && is_last
                && self.is_clean(range.first, range.last, |_| true))
            .then_some(Redundant::All);
        }
        if is_in_department(self.cx, directive, cop) {
            self.redundant_department(cop, range.first, last.last)
        } else {
            self.is_clean(range.first, last.last, |name| name == cop)
                .then(|| Redundant::Cop(cop.to_owned()))
        }
    }

    fn collect(&mut self) {
        let cx = self.cx;
        for &directive in &cx.comment_config.detached {
            let cops: Vec<&str> = if directive.is_next() {
                directive.signed_args().iter().map(|arg| arg.1).collect()
            } else {
                directive.raw_cop_names()
            };
            for cop in cops {
                self.note(directive, Redundant::Cop(cop.to_owned()));
            }
        }
        for (cop, ranges) in &cx.comment_config.ranges {
            if ranges.is_empty() || self.is_skipped(cop) {
                continue;
            }
            for pair in ranges.windows(2) {
                let [previous, range] = pair else { continue };
                if self.is_ignored(range) || !follows(previous, range) {
                    continue;
                }
                let Some(directive) = range.directive else {
                    continue;
                };
                if is_unchecked(&directive) || directive.is_disabled_all() {
                    continue;
                }
                let redundant = if is_in_department(cx, &directive, cop) {
                    self.redundant_department(cop, range.first, range.last)
                } else {
                    Some(Redundant::Cop(cop.clone()))
                };
                if let Some(redundant) = redundant {
                    self.note(directive, redundant);
                }
            }
            let is_final = |range: &DisabledRange<'_>| {
                range.last == i64::MAX
                    && cx.all.registry().contains(cop)
                    && !cx.all.status(cop).is_true()
            };
            let ends = chain_ends(cx, cop, ranges);
            for (index, range) in ranges.iter().enumerate() {
                if self.is_ignored(range) || is_final(range) {
                    continue;
                }
                let Some(directive) = range.directive.filter(|d| !is_unchecked(d)) else {
                    continue;
                };
                let (next, last) = (ranges.get(index + 1), &ranges[ends[index]]);
                if let Some(redundant) = self.redundant_range(cop, &directive, range, next, last) {
                    self.note(directive, redundant);
                }
            }
        }
    }
}

fn is_unchecked(directive: &Directive<'_>) -> bool {
    directive.is_push() || directive.is_pop() || directive.is_next()
}

fn message(what: &str, cops: &str) -> String {
    format!("Unnecessary {what} of {cops}.")
}

fn is_previous_line_blank(range: Range<'_>) -> bool {
    match range.line() {
        1 => {
            let text = &range.src.text;
            text.ends_with('\n') || range.src.line(range.src.line_count()).is_blank()
        }
        line => range.src.line(line - 1).is_blank(),
    }
}

fn remove_comment<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, directive: Directive<'a>) {
    let comment = directive.comment.range;
    let own = directive.range_with_reason();
    let range = if is_previous_line_blank(own)
        && cx.is_comment_only_line(own.line())
        && own.begin_pos() == comment.begin_pos()
    {
        with_surrounding_space(own, Space::RIGHT)
    } else {
        let right = if own.begin_pos() == 0 {
            Space::RIGHT
        } else {
            Space::RIGHT.no_newlines()
        };
        with_surrounding_space(with_surrounding_space(own, Space::LEFT), right)
    };
    let rest = comment
        .source()
        .replace(range.source().trim_matches(is_space), "");
    if rest.is_empty() || rest.starts_with('#') {
        fix.remove(range);
    } else {
        fix.replace(range, " # ");
    }
}

fn range_in_list<'a>(index: usize, ranges: &[Range<'a>]) -> Range<'a> {
    let mut range = ranges[index];
    let only_commas_follow = ranges[index..].windows(2).all(|pair| {
        let between = range.src.slice(pair[0].end_pos(), pair[1].begin_pos());
        between.trim_matches(is_space) == ","
    });
    if ranges.last().is_some_and(|last| last.ends_its_line()) && only_commas_follow {
        range = with_surrounding_comma(with_surrounding_space(range, Space::LEFT), Side::Left);
    }
    with_surrounding_space(
        with_surrounding_comma(range, Side::Right),
        Space::RIGHT.no_newlines(),
    )
}

fn report<'a>(cx: &Cx<'a>, directive: Directive<'a>, cops: &BTreeSet<Redundant>) -> Option<()> {
    let registry = cx.all.registry();
    if directive.is_disabled_all() || directive.directive_count() == cops.len() {
        let mut sorted: Vec<_> = cops.iter().collect();
        sorted.sort_by_cached_key(|cop| cop.sort_key());
        let names: Vec<_> = sorted.iter().map(|cop| cop.describe(registry)).collect();
        let what = if directive.is_enable_next() {
            "enabling"
        } else {
            "disabling"
        };
        let message = message(what, &names.join(", "));
        let is_misplaced =
            (directive.is_disable_next() || directive.is_next() || directive.is_enable_next())
                && !cx.is_comment_only_line(directive.line());
        if is_misplaced || cops.iter().any(|cop| cop.is_unknown(registry)) {
            cx.offense(directive.range(), message);
        } else {
            cx.add(directive.range(), message, |fix| {
                remove_comment(cx, fix, directive);
            });
        }
        return Some(());
    }
    let mut found = Vec::new();
    for cop in cops {
        let name = cop.name();
        let base = name.rsplit('/').next().unwrap_or(name);
        let (at, length) = directive
            .position_of(name)
            .map(|at| (at, name.chars().count()))
            .or_else(|| {
                directive
                    .position_of(base)
                    .map(|at| (at, base.chars().count()))
            })?;
        let begin = directive.comment.range.begin_pos() + at;
        found.push((cx.range(begin, begin + length), cop));
    }
    found.sort_by_key(|(range, _)| range.begin_pos());
    let ranges: Vec<_> = found.iter().map(|(range, _)| *range).collect();
    for (index, (range, cop)) in found.iter().enumerate() {
        let message = message("disabling", &cop.describe(registry));
        if cop.is_unknown(registry) {
            cx.offense(*range, message);
        } else {
            cx.add(*range, message, |fix| {
                fix.remove(range_in_list(index, &ranges));
            });
        }
    }
    Some(())
}

fn lines_by_cop(offenses: &[Offense]) -> BTreeMap<&str, Vec<(i64, i64)>> {
    let mut by_cop: BTreeMap<&str, Vec<_>> = BTreeMap::new();
    for offense in offenses {
        let lines = (signed(offense.line), signed(offense.last_line));
        by_cop.entry(offense.cop).or_default().push(lines);
    }
    for lines in by_cop.values_mut() {
        lines.sort_unstable();
        let mut furthest = i64::MIN;
        for (_, last) in lines {
            furthest = furthest.max(*last);
            *last = furthest;
        }
    }
    by_cop
}

pub fn check(cx: &Cx<'_>, offenses: &[Offense], except: &[&str]) {
    let mut check = Check {
        cx,
        offenses: lines_by_cop(offenses),
        except,
        own: cx
            .comment_config
            .ranges
            .get(COP.name)
            .map(|own| reaches(own)),
        indexes: FxHashMap::default(),
        found: Vec::new(),
    };
    check.collect();
    for (directive, cops) in check.found {
        if report(cx, directive, &cops).is_none() {
            return;
        }
    }
}
