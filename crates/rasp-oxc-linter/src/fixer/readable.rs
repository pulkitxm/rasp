use std::path::Path;

use cow_utils::CowUtils;
use oxc_allocator::Allocator;
use oxc_parser::{ParseOptions, Source};
use oxc_semantic::SemanticBuilder;

use crate::loader::{JavaScriptSource, PartialLoader, source_type};

use super::{FixResult, Fixer, Message, PossibleFixes, comments_in};

const MOST_TRIALS: usize = 128;

fn can_be_read(text: &str, section: &JavaScriptSource) -> bool {
    let allocator = Allocator::default();
    let text = &text[section.start as usize..section.end as usize];
    let options = ParseOptions {
        parse_regular_expression: true,
        allow_return_outside_function: true,
        ..ParseOptions::default()
    };
    let parsed =
        Source::from_str(text, section.source_type, &allocator).parse_with_options(options);
    parsed.diagnostics.is_empty()
        && SemanticBuilder::new_linter()
            .with_check_syntax_error(true)
            .build(allocator.alloc(parsed.program))
            .diagnostics
            .is_empty()
}

fn scripts(path: &Path, text: &str) -> Vec<JavaScriptSource> {
    let extension = path.extension().and_then(|extension| extension.to_str());
    if let Some(loader) = extension.and_then(PartialLoader::from_ext) {
        loader.parse(text)
    } else if let (Ok(kind), Ok(len)) = (source_type(path), u32::try_from(text.len())) {
        let kind = if kind.is_javascript() { kind.with_jsx(true) } else { kind };
        vec![JavaScriptSource::new(kind, len)]
    } else {
        Vec::new()
    }
}

fn readable_parts(path: &Path, text: &str) -> Vec<bool> {
    scripts(path, text).iter().map(|section| can_be_read(text, section)).collect()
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

fn ends_of_scripts(text: &str) -> usize {
    text.cow_to_ascii_lowercase().matches("</script").count()
}

pub fn fix_readably<'a>(
    path: &Path,
    source_text: &'a str,
    messages: Vec<Message>,
) -> FixResult<'a> {
    let all = Fixer::new(source_text, messages.clone(), None).fix();
    if !all.fixed {
        return all;
    }
    let before = readable_parts(path, source_text);
    let can_still_be_read = |text: &str| {
        let after = readable_parts(path, text);
        if before.len() == after.len() {
            return before.iter().zip(after).all(|(old, new)| new || !old);
        }
        before.iter().all(|old| *old)
            && after.iter().all(|new| *new)
            && after.len() < before.len()
            && ends_of_scripts(text) == ends_of_scripts(source_text)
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
