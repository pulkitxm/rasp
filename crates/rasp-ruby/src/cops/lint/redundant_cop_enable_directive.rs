use rustc_hash::FxHashMap;

use crate::cop::{Cop, CopDef, Cx};
use crate::directive::{Directive, Registry};
use crate::rewriter::Corrector;
use crate::source::{Range, is_space};
use crate::util::{Space, is_blank, with_surrounding_space};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(RedundantCopEnableDirective),
    ..CopDef::new("Lint/RedundantCopEnableDirective")
};

struct RedundantCopEnableDirective;

fn is_self_closing(directive: &Directive<'_>) -> bool {
    directive.is_push()
        || directive.is_pop()
        || directive.is_disable_next()
        || directive.is_next()
        || directive.is_enable_next()
}

fn extra_enables<'a>(cx: &Cx<'a>) -> Vec<(Directive<'a>, Vec<String>)> {
    if cx.comment_config.directives.is_empty() {
        return Vec::new();
    }
    let mut disabled: FxHashMap<String, usize> = cx
        .all
        .registry()
        .names()
        .iter()
        .filter(|name| !cx.all.status(name).is_true())
        .map(|&name| (name.to_owned(), 1))
        .collect();
    let mut extras = Vec::new();
    for &directive in &cx.comment_config.directives {
        if !cx.is_comment_only_line(directive.line()) || is_self_closing(&directive) {
            continue;
        }
        let mut extra = Vec::new();
        if directive.is_enabled_all() {
            let mut enabled = false;
            for count in disabled.values_mut().filter(|count| **count > 0) {
                *count -= 1;
                enabled = true;
            }
            if !enabled {
                extra.push("all".to_owned());
            }
        } else {
            for name in directive.cop_names(cx.all.registry()) {
                let count = disabled.entry(name.clone()).or_default();
                if directive.is_disabled() {
                    *count += 1;
                } else if *count > 0 {
                    *count -= 1;
                } else {
                    extra.push(name);
                }
            }
        }
        if !extra.is_empty() {
            extras.push((directive, extra));
        }
    }
    extras
}

fn remove_directive<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, directive: Directive<'a>) {
    let range = directive.range_with_reason();
    let comment = directive.comment.range;
    let rest = comment
        .src
        .slice(range.end_pos(), comment.end_pos())
        .trim_start_matches(is_space);
    if rest.is_empty() || rest.starts_with('#') {
        let space = if cx.is_comment_only_line(directive.line()) {
            Space::RIGHT
        } else {
            Space::RIGHT.no_newlines()
        };
        fix.remove(with_surrounding_space(range, space));
    } else {
        fix.replace(range, "#");
    }
}

fn range_with_comma<'a>(comment: Range<'a>, name: Range<'a>) -> Range<'a> {
    let src = comment.src;
    let (mut begin, mut end) = (name.begin_pos(), name.end_pos());
    while begin > comment.begin_pos() && src.char_before(begin).is_some_and(is_blank) {
        begin -= 1;
    }
    while end < comment.end_pos() && src.char(end).is_some_and(is_blank) {
        end += 1;
    }
    let after = |at: usize| src.char(at).filter(|_| at < comment.end_pos());
    if src.char_before(begin) == Some(',') {
        src.range(begin - 1, end)
    } else if after(end) == Some(',') {
        src.range(begin + usize::from(after(end + 1) != Some(' ')), end + 1)
    } else {
        comment
    }
}

impl<'a> Cop<'a> for RedundantCopEnableDirective {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        if cx.root.is_none() {
            return;
        }
        for (directive, extra) in extra_enables(cx) {
            let extra: Vec<&str> = extra.iter().map(String::as_str).collect();
            for &cop in &extra {
                let name = if directive.is_in_department(cop, cx.all.registry()) {
                    cop.split('/').next().unwrap_or(cop)
                } else {
                    cop
                };
                let Some(at) = directive.position_of(name) else {
                    return;
                };
                let begin = directive.comment.range.begin_pos() + at;
                let range = cx.range(begin, begin + name.chars().count());
                let shown = if name == "all" { "all cops" } else { name };
                cx.add(range, format!("Unnecessary enabling of {shown}."), |fix| {
                    if directive.is_same_list(&extra, cx.all.registry()) {
                        remove_directive(cx, fix, directive);
                    } else {
                        fix.remove(range_with_comma(directive.comment.range, range));
                    }
                });
            }
        }
        let mut depth = 0_usize;
        for &directive in &cx.comment_config.directives {
            if directive.is_push() {
                depth += 1;
            } else if directive.is_pop() && depth > 0 {
                depth -= 1;
            } else if directive.is_pop() {
                cx.add(
                    directive.range(),
                    "Unnecessary `rubocop:pop` without a matching `rubocop:push`.",
                    |fix| remove_directive(cx, fix, directive),
                );
            }
        }
    }
}
