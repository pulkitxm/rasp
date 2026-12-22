use std::collections::HashSet;

use crate::comment_config::statement_scope_after;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::AllCops;
use crate::directive::{Directive, Registry as _};
use crate::file::Comment;
use crate::rewriter::Corrector;
use crate::ruby_regex::Regexp;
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

fn is_opened_by(range: Option<Directive<'_>>, directive: &Directive<'_>) -> bool {
    range.is_some_and(|opening| opening.comment.range == directive.comment.range)
}

fn single_closing_line(cx: &Cx<'_>, directive: &Directive<'_>) -> Option<usize> {
    let ends: HashSet<_> = cx
        .comment_config
        .ranges
        .values()
        .flatten()
        .filter(|range| is_opened_by(range.directive, directive))
        .map(|range| range.last)
        .collect();
    let end = ends.iter().next().filter(|_| ends.len() == 1)?;
    usize::try_from(*end).ok()
}

fn wrapped_statement_end(cx: &Cx<'_>, directive: &Directive<'_>) -> Option<usize> {
    let (first, last) = statement_scope_after(cx.file, directive.line())?;
    (first == directive.line() + 1).then_some(last)
}

fn closing_enable<'a>(cx: &Cx<'a>, directive: &Directive<'a>) -> Option<Directive<'a>> {
    let line = single_closing_line(cx, directive)?;
    let closing = Directive::new(cx.comment_at_line(line)?);
    let is_pair = wrapped_statement_end(cx, directive)? + 1 == line
        && closing.is_enabled()
        && sorted_names(&closing) == sorted_names(directive);
    is_pair.then_some(closing)
}

fn balancing_pop<'a>(cx: &Cx<'a>, push: &Directive<'a>) -> Option<Directive<'a>> {
    let mut depth = 0;
    for directive in &cx.comment_config.directives {
        if directive.line() <= push.line() {
            continue;
        }
        if directive.is_push() {
            depth += 1;
        } else if directive.is_pop() {
            if depth == 0 {
                return Some(*directive);
            }
            depth -= 1;
        }
    }
    None
}

fn closing_disable<'a>(cx: &Cx<'a>, directive: &Directive<'a>) -> Option<Directive<'a>> {
    let line = wrapped_statement_end(cx, directive)? + 1;
    let closing = cx
        .comment_at_line(line)
        .filter(|_| cx.is_comment_only_line(line))
        .map(Directive::new)?;
    let is_closing = closing.is_disabled()
        && !closing.is_disable_next()
        && sorted_names(&closing) == sorted_names(directive);
    let is_reopened = |name: &String| {
        let ranges = cx
            .comment_config
            .ranges
            .get(&AllCops.qualified_cop_name(name));
        ranges.is_some_and(|ranges| {
            ranges
                .iter()
                .any(|range| range.last == signed(directive.line()))
                && ranges
                    .iter()
                    .any(|range| is_opened_by(range.directive, &closing))
        })
    };
    (is_closing && directive.cop_names(&AllCops).iter().all(is_reopened)).then_some(closing)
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
    let found = Regexp::new(&format!(r"\b{mode}\b"), "")
        .find(text)
        .map_or(text.len(), |found| found.end());
    let (before, after) = text.split_at(found);
    format!("{before}-next{after}")
}

fn remove_line<'a>(fix: &mut Corrector<'a>, comment: Comment<'a>) {
    fix.remove(by_whole_lines(comment.range, true));
}

fn check<'a>(cx: &Cx<'a>, directive: &Directive<'a>) {
    let comment = directive.comment;
    if directive.is_disabled() && !directive.is_disable_next() {
        let Some(mode) = directive.mode.map(|mode| mode.name()) else {
            return;
        };
        if let Some(enable) = closing_enable(cx, directive) {
            let message = format!(
                "Use `{mode}-next` instead of a `{mode}`/`enable` pair around a single statement."
            );
            cx.add(comment.range, message, |fix| {
                fix.replace(comment, with_next(comment, mode));
                remove_line(fix, enable.comment);
            });
        }
    } else if directive.is_push() && !directive.signed_args().is_empty() {
        let pop = balancing_pop(cx, directive).filter(|pop| {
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
        && let Some(closing) = closing_disable(cx, directive)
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
        for directive in &cx.comment_config.directives {
            if cx.is_comment_only_line(directive.line()) {
                check(cx, directive);
            }
        }
    }
}
