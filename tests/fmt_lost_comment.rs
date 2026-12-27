#![cfg(feature = "js")]

use oxc_allocator::{Allocator, ArenaVec};
use oxc_formatter::{
    JsFormatContext, JsFormatOptions, Source, SourceType, format, parse_for_format,
    without_lost_comments,
};
use oxc_formatter_core::{Document, Formatted};

const TEXT: &str = "let a = 1; /* é */\nlet b = 2; // last\n";

#[test]
fn a_file_that_prints_every_comment_is_accepted() {
    let allocator = Allocator::default();
    let source = Source::from_str(TEXT, SourceType::mjs(), &allocator);
    let formatted = format(source, JsFormatOptions::default()).result;
    assert!(formatted.is_ok_and(|formatted| without_lost_comments(formatted).is_ok()));
}

#[test]
fn output_without_a_comment_of_the_file_is_refused_and_the_comment_named() {
    let allocator = Allocator::default();
    let source = Source::from_str(TEXT, SourceType::mjs(), &allocator);
    let program = allocator.alloc(parse_for_format(source).program);
    let context = JsFormatContext::new(
        TEXT,
        SourceType::mjs(),
        &program.comments,
        JsFormatOptions::default(),
    );
    let nothing = Document::new(ArenaVec::new_in(&&allocator), Vec::new());
    let refusal = without_lost_comments(Formatted::new(nothing, context))
        .err()
        .unwrap_or_else(|| panic!("the lost comment went unnoticed"));
    assert_eq!(
        refusal.message,
        "The file stays as it is, or it would lose the comment"
    );
    let offset = refusal
        .labels
        .iter()
        .next()
        .map(oxc_span::LabeledSpan::offset);
    assert_eq!(
        offset.and_then(|offset| usize::try_from(offset).ok()),
        TEXT.find("/*")
    );
}

#[test]
fn a_question_mark_alone_is_no_type() {
    for text in [
        "type P = {title:?,items:{}}",
        "class A { a: ? }",
        "let a: ? = 1;",
        "let a: Array<?>;",
    ] {
        let allocator = Allocator::default();
        let source = Source::from_str(text, SourceType::ts(), &allocator);
        let error = format(source, JsFormatOptions::default())
            .result
            .and_then(without_lost_comments)
            .err()
            .unwrap_or_else(|| panic!("{text} was accepted"));
        assert_eq!(error.message, "Expected a type but found `?`", "{text}");
        let offset = error
            .labels
            .iter()
            .next()
            .map(oxc_span::LabeledSpan::offset);
        assert_eq!(
            offset.and_then(|offset| usize::try_from(offset).ok()),
            text.find('?'),
            "{text}"
        );
    }
}
