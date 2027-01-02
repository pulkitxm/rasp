use rustc_hash::{FxHashMap, FxHashSet};

use crate::comment_config::statement_scope_after;
use crate::cop::{Cop, CopDef, Cx};
use crate::directive::{Directive, Registry as _};
use crate::file::Comment;
use crate::rewriter::Corrector;
use crate::ruby_regex::Regexp;
use crate::source::Range;
use crate::util::{by_whole_lines, signed};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(DirectiveScope),
    ..CopDef::new("Style/DirectiveScope")
};

struct DirectiveScope;

fn sorted_names<'a>(directive: &Directive<'a>) -> Vec<&'a str> {
    let mut names = directive.raw_cop_names();
    names.sort_unstable();
    names
}

#[derive(Default)]
struct Ranges<'a> {
    ends: FxHashMap<Range<'a>, Option<i64>>,
    ending: FxHashSet<(&'a str, i64)>,
    opened: FxHashSet<(&'a str, Range<'a>)>,
}

impl<'a> Ranges<'a> {
    fn new(cx: &Cx<'a>) -> Self {
        let mut found = Self::default();
        for (cop, ranges) in &cx.comment_config.ranges {
            for range in ranges {
                found.ending.insert((cop, range.last));
                let Some(opening) = range.directive.map(|opening| opening.comment.range) else {
                    continue;
                };
                found.opened.insert((cop, opening));
                let end = found.ends.entry(opening).or_insert(Some(range.last));
                if *end != Some(range.last) {
                    *end = None;
                }
            }
        }
        found
    }

    fn single_closing_line(&self, directive: &Directive<'a>) -> Option<usize> {
        let end = self.ends.get(&directive.comment.range).copied().flatten()?;
        usize::try_from(end).ok()
    }

    fn is_reopened(&self, cop: &str, directive: &Directive<'a>, closing: &Directive<'a>) -> bool {
        self.ending.contains(&(cop, signed(directive.line())))
            && self.opened.contains(&(cop, closing.comment.range))
    }
}

fn wrapped_statement_end(cx: &Cx<'_>, directive: &Directive<'_>) -> Option<usize> {
    let (first, last) = statement_scope_after(cx.file, directive.line())?;
    (first == directive.line() + 1).then_some(last)
}

fn closing_enable<'a>(
    cx: &Cx<'a>,
    ranges: &Ranges<'a>,
    directive: &Directive<'a>,
) -> Option<Directive<'a>> {
    let line = ranges.single_closing_line(directive)?;
    let closing = Directive::new(cx.comment_at_line(line)?);
    let is_pair = wrapped_statement_end(cx, directive)? + 1 == line
        && closing.is_enabled()
        && sorted_names(&closing) == sorted_names(directive);
    is_pair.then_some(closing)
}

fn closing_disable<'a>(
    cx: &Cx<'a>,
    ranges: &Ranges<'a>,
    directive: &Directive<'a>,
) -> Option<Directive<'a>> {
    let line = wrapped_statement_end(cx, directive)? + 1;
    let closing = cx
        .comment_at_line(line)
        .filter(|_| cx.is_comment_only_line(line))
        .map(Directive::new)?;
    let is_closing = closing.is_disabled()
        && !closing.is_disable_next()
        && sorted_names(&closing) == sorted_names(directive);
    let is_reopened = |name: &String| {
        let cop = cx.all.registry().qualified_cop_name(name);
        ranges.is_reopened(&cop, directive, &closing)
    };
    (is_closing
        && directive
            .cop_names(cx.all.registry())
            .iter()
            .all(is_reopened))
    .then_some(closing)
}

fn push_replacement(directive: &Directive<'_>) -> (&'static str, String) {
    let args = directive.signed_args();
    let has = |sign: char| args.iter().any(|(s, _)| *s == sign);
    let (mode, cops) = if has('-') && has('+') {
        ("next", directive.cops.unwrap_or_default().to_owned())
    } else {
        let names: Vec<_> = args.iter().map(|(_, name)| *name).collect();
        let mode = if has('-') {
            "disable-next"
        } else {
            "enable-next"
        };
        (mode, names.join(", "))
    };
    let reason = directive
        .reason()
        .map_or_else(String::new, |reason| format!(" -- {reason}"));
    (mode, format!("# rubocop:{mode} {cops}{reason}"))
}

fn with_next(comment: Comment<'_>, mode: &str) -> String {
    let text = comment.text();
    let found = Regexp::shared(&format!(r"\b{mode}\b"), "")
        .find(text)
        .map_or(text.len(), |found| found.end());
    let (before, after) = text.split_at(found);
    format!("{before}-next{after}")
}

fn remove_line<'a>(fix: &mut Corrector<'a>, comment: Comment<'a>) {
    fix.remove(by_whole_lines(comment.range, true));
}

fn check<'a>(cx: &Cx<'a>, ranges: &Ranges<'a>, directive: &Directive<'a>) {
    let comment = directive.comment;
    if directive.is_disabled() && !directive.is_disable_next() {
        let Some(mode) = directive.mode.map(|mode| mode.name()) else {
            return;
        };
        if let Some(enable) = closing_enable(cx, ranges, directive) {
            let message = format!(
                "Use `{mode}-next` instead of a `{mode}`/`enable` pair around a single statement."
            );
            cx.add(comment.range, message, |fix| {
                fix.replace(comment, with_next(comment, mode));
                remove_line(fix, enable.comment);
            });
        }
    } else if directive.is_push() && !directive.signed_args().is_empty() {
        let pop = cx.comment_config.matching_pop(directive).filter(|pop| {
            cx.is_comment_only_line(pop.line())
                && wrapped_statement_end(cx, directive).is_some_and(|end| end + 1 == pop.line())
        });
        if let Some(pop) = pop {
            let (mode, replacement) = push_replacement(directive);
            let message =
                format!("Use `{mode}` instead of `push`/`pop` around a single statement.");
            cx.add(comment.range, message, |fix| {
                fix.replace(comment, &replacement);
                remove_line(fix, pop.comment);
            });
        }
    } else if directive.is_enabled()
        && !directive.is_enable_next()
        && !directive.is_all_cops()
        && let Some(closing) = closing_disable(cx, ranges, directive)
    {
        cx.add(
            comment.range,
            "Use `enable-next` instead of an `enable`/`disable` pair around a single statement.",
            |fix| {
                fix.replace(comment, with_next(comment, "enable"));
                remove_line(fix, closing.comment);
            },
        );
    }
}

impl<'a> Cop<'a> for DirectiveScope {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        if cx.comment_config.directives.is_empty() {
            return;
        }
        let ranges = Ranges::new(cx);
        for directive in &cx.comment_config.directives {
            if cx.is_comment_only_line(directive.line()) {
                check(cx, &ranges, directive);
            }
        }
    }
}
