#![cfg(feature = "js")]

use oxc_allocator::Allocator;
use oxc_formatter::{
    JsFormatOptions, Source, SourceType, format_program, parse_for_format, without_lost_comments,
};

const TEXT: &str = "let a = 1; // é\nlet b = 2; /* last */\n";

fn refusal(hides_last: bool) -> Option<(String, usize)> {
    let allocator = Allocator::default();
    let source = Source::from_str(TEXT, SourceType::mjs(), &allocator);
    let mut program = parse_for_format(source).program;
    if hides_last && let Some(comment) = program.comments.last_mut() {
        comment.span.end += 100;
    }
    let program = allocator.alloc(program);
    let formatted = format_program(&allocator, program, JsFormatOptions::default());
    let error = without_lost_comments(formatted).err()?;
    let offset = error.labels.iter().next().map_or(0, |label| label.offset());
    Some((
        error.message.to_string(),
        usize::try_from(offset).unwrap_or(0),
    ))
}

#[test]
fn a_program_that_prints_every_comment_is_accepted() {
    assert_eq!(refusal(false), None);
}

#[test]
fn a_program_that_would_lose_a_comment_is_refused_and_the_comment_named() {
    assert_eq!(
        refusal(true),
        Some((
            "The file stays as it is, or it would lose the comment".to_owned(),
            TEXT.find("/* last */").unwrap_or(0)
        ))
    );
}
