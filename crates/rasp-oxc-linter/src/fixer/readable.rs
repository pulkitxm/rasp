use std::path::Path;

use cow_utils::CowUtils;
use oxc_allocator::Allocator;
use oxc_ast::AstKind;
use oxc_parser::{ParseOptions, Source};
use oxc_semantic::SemanticBuilder;
use oxc_span::GetSpan;
use oxc_syntax::{line_terminator::is_line_terminator, operator::BinaryOperator};

use crate::loader::{JavaScriptSource, PartialLoader, source_type};

use super::{Fix, FixResult, Fixer, Message, PossibleFixes, comments_in};

const MOST_TRIALS: usize = 128;

fn starts_on_a_later_line(between: &str, sign: char) -> bool {
    let mut rest = between;
    loop {
        rest = rest.trim_start();
        let comment = if rest.starts_with("//") {
            rest.find(is_line_terminator)
        } else if rest.starts_with("/*") {
            rest.find("*/").map(|end| end + 2)
        } else {
            break;
        };
        rest = &rest[comment.unwrap_or(rest.len())..];
    }
    rest.starts_with(sign) && between[..between.len() - rest.len()].contains(is_line_terminator)
}

fn continues_the_line_above(kind: AstKind<'_>, text: &str) -> bool {
    let (before, sign) = match kind {
        AstKind::CallExpression(call) => {
            let types = call.type_arguments.as_ref().map(|types| types.span.end);
            (types.unwrap_or(call.callee.span().end), '(')
        }
        AstKind::ComputedMemberExpression(member) => (member.object.span().end, '['),
        AstKind::TaggedTemplateExpression(template) => {
            let types = template.type_arguments.as_ref().map(|types| types.span.end);
            (types.unwrap_or(template.tag.span().end), '`')
        }
        AstKind::BinaryExpression(binary) => {
            let sign = match binary.operator {
                BinaryOperator::Addition => '+',
                BinaryOperator::Subtraction => '-',
                BinaryOperator::Division => '/',
                _ => return false,
            };
            (binary.left.span().end, sign)
        }
        _ => return false,
    };
    starts_on_a_later_line(&text[before as usize..kind.span().end as usize], sign)
}

fn joined_lines(text: &str, section: &JavaScriptSource) -> Option<usize> {
    let allocator = Allocator::default();
    let text = &text[section.start as usize..section.end as usize];
    let options = ParseOptions {
        parse_regular_expression: true,
        allow_return_outside_function: true,
        ..ParseOptions::default()
    };
    let parsed =
        Source::from_str(text, section.source_type, &allocator).parse_with_options(options);
    if !parsed.diagnostics.is_empty() {
        return None;
    }
    let built = SemanticBuilder::new_linter()
        .with_check_syntax_error(true)
        .build(allocator.alloc(parsed.program));
    let nodes = built.semantic.nodes().iter();
    built
        .diagnostics
        .is_empty()
        .then(|| nodes.filter(|node| continues_the_line_above(node.kind(), text)).count())
}

fn scripts(path: &Path, text: &str) -> Vec<JavaScriptSource> {
    let extension = path.extension().and_then(|extension| extension.to_str());
    if let Some(loader) = extension.and_then(PartialLoader::from_ext) {
        loader.every_section(text)
    } else if let (Ok(kind), Ok(len)) = (source_type(path), u32::try_from(text.len())) {
        let kind = if kind.is_javascript() { kind.with_jsx(true) } else { kind };
        vec![JavaScriptSource::new(kind, len)]
    } else {
        Vec::new()
    }
}

fn readable_parts(path: &Path, text: &str) -> Vec<Option<usize>> {
    scripts(path, text).iter().map(|section| joined_lines(text, section)).collect()
}

fn with_the_line_ends_of(source_text: &str, messages: &mut [Message]) {
    let lines = source_text.matches('\n').count();
    if lines == 0 || source_text.matches("\r\n").count() != lines {
        return;
    }
    let change = |fix: &mut Fix| {
        if fix.content.contains('\n') {
            let plain = fix.content.cow_replace("\r\n", "\n");
            fix.content = plain.cow_replace('\n', "\r\n").into_owned().into();
        }
    };
    for message in messages {
        match &mut message.fixes {
            PossibleFixes::None => {}
            PossibleFixes::Single(fix) => change(fix),
            PossibleFixes::Multiple(fixes) => fixes.iter_mut().for_each(change),
        }
    }
}

pub fn keep_comments(path: &Path, source_text: &str, messages: &mut [Message]) {
    if messages.iter().all(|message| message.fixes.is_empty()) {
        return;
    }
    let mut comments = Vec::new();
    for script in scripts(path, source_text) {
        let text = &source_text[script.start as usize..script.end as usize];
        comments.extend(comments_in(text, script.source_type).into_iter().map(|mut comment| {
            comment.span = comment.span.move_right(script.start);
            comment
        }));
    }
    for message in messages {
        let fixes = std::mem::replace(&mut message.fixes, PossibleFixes::None);
        message.fixes = fixes.keeping_comments(source_text, &comments);
    }
}

pub fn fix_readably<'a>(
    path: &Path,
    source_text: &'a str,
    mut messages: Vec<Message>,
) -> FixResult<'a> {
    with_the_line_ends_of(source_text, &mut messages);
    let all = Fixer::new(source_text, messages.clone(), None).fix();
    if !all.fixed {
        return all;
    }
    let before = readable_parts(path, source_text);
    let can_still_be_read = |text: &str| {
        let after = readable_parts(path, text);
        before.len() == after.len()
            && before
                .iter()
                .zip(after)
                .all(|(old, new)| old.is_none_or(|old| new.is_some_and(|new| new <= old)))
    };
    if can_still_be_read(&all.fixed_code) {
        return all;
    }
    let mut kept = Vec::new();
    let mut refused = Vec::new();
    let mut parts = vec![messages];
    let mut trials = 0;
    while let Some(mut part) = parts.pop() {
        if trials == MOST_TRIALS {
            refused.append(&mut part);
            continue;
        }
        trials += 1;
        let trial = kept.iter().chain(&part).cloned().collect();
        if can_still_be_read(&Fixer::new(source_text, trial, None).fix().fixed_code) {
            kept.append(&mut part);
        } else if part.len() < 2 {
            refused.append(&mut part);
        } else {
            let second = part.split_off(part.len() / 2);
            parts.extend([second, part]);
        }
    }
    let mut result = Fixer::new(source_text, kept, None).fix();
    result.messages.append(&mut refused);
    result
}
