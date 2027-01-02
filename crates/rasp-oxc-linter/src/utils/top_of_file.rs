use oxc_ast::Comment;
use oxc_span::{GetSpan, Span};

use crate::{
    LintContext,
    fixer::{RuleFix, RuleFixer},
};

const ABOUT_THE_FILE: [&str; 10] = [
    "@jest-",
    "@vitest-",
    "@ts-nocheck",
    "@ts-check",
    "@flow",
    "@noflow",
    "@license",
    "@preserve",
    "@copyright",
    "@file",
];

fn is_about_the_file(ctx: &LintContext, comment: &Comment) -> bool {
    let text = ctx.source_range(comment.span).to_ascii_lowercase();
    let behind = &ctx.source_text()[comment.span.end as usize..];
    let space = &behind[..behind.len() - behind.trim_start().len()];
    ABOUT_THE_FILE.iter().any(|word| text.contains(word))
        || space.matches('\n').count() > 1
        || text.starts_with("/*!")
}

pub fn insert_at_the_top<'a>(
    ctx: &LintContext<'a>,
    fixer: &RuleFixer<'_, 'a>,
    statement: &str,
) -> RuleFix {
    let program = ctx.nodes().program();
    if let Some(directive) = program.directives.last() {
        return fixer.insert_text_after_range(directive.span, format!("\n{statement}"));
    }
    let code = program.body.first().map_or(program.span.end, |first| first.span().start);
    let comment = ctx
        .semantic()
        .comments()
        .iter()
        .take_while(|comment| comment.span.end <= code)
        .filter(|comment| is_about_the_file(ctx, comment))
        .last()
        .map(|comment| comment.span);
    if let Some(above) = comment.or_else(|| program.hashbang.as_ref().map(|first| first.span)) {
        let behind = ctx.source_text()[above.end as usize..].trim_start_matches([' ', '\t']);
        let end = if behind.is_empty() || behind.starts_with(['\n', '\r']) { "" } else { "\n" };
        return fixer.insert_text_after_range(above, format!("\n{statement}{end}"));
    }
    let mark = if ctx.source_text().starts_with('\u{feff}') { 3 } else { 0 };
    fixer.insert_text_before_range(Span::empty(mark), format!("{statement}\n"))
}
