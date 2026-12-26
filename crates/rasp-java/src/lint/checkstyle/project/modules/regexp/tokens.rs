use super::super::super::Check;
use super::super::super::options::{Kinds, Options};
use super::message;
use crate::lint::checkstyle::text::{Allowed, unicode_literals};
use crate::lint::checkstyle::tree::Kind;

pub(super) fn todo(options: &mut Options<'_>) -> Check {
    if options.given("tokens").is_some() {
        options.refuse("tokens");
    }
    let format = options.pattern("format", "TODO:");
    Box::new(move |source, found| {
        for comment in source.file.single_comments(0, u32::MAX) {
            let text = source.file.text(comment.start, comment.end);
            let content = text.strip_prefix("//").unwrap_or_else(|| {
                let text = text.strip_prefix("/*").unwrap_or(text);
                text.strip_suffix("*/").unwrap_or(text)
            });
            let ends_line =
                text.starts_with("//") && (comment.end as usize) < source.file.source.len();
            let mut lines = content.split(['\n', '\r']);
            if ends_line && format.finds("") || lines.any(|line| format.finds(line)) {
                found.token(comment.start + 2, "The comment matches the pattern");
            }
        }
    })
}

pub(super) fn illegal_token(options: &mut Options<'_>) -> Check {
    let kinds = any_tokens(options, "LABELED_STAT");
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if kinds.has(source.kind(at)) {
                let name = source.kind(at).name();
                found.node(source, at, format!("`{name}` is not allowed"));
            }
        }
    })
}

pub(super) fn illegal_text(options: &mut Options<'_>) -> Check {
    let kinds = options.kinds("tokens", &[], &WITH_TEXT);
    let flags = if options.flag("ignoreCase", false) {
        "i"
    } else {
        ""
    };
    let format = options.pattern_with("format", "^$", flags);
    let message = message(options, "The text matches the pattern");
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if kinds.has(source.kind(at)) && format.finds(source.text(at)) {
                found.node(source, at, message.as_str());
            }
        }
    })
}

pub(super) fn unicode_escapes(options: &mut Options<'_>) -> Check {
    let allowed = Allowed {
        control: options.flag("allowEscapesForControlCharacters", false),
        unprintable: options.flag("allowNonPrintableEscapes", false),
        explained: options.flag("allowByTailComment", false),
        whole: options.flag("allowIfAllCharactersEscaped", false),
    };
    if options.given("tokens").is_some() {
        options.refuse("tokens");
    }
    Box::new(move |source, found| {
        unicode_literals(source.file, &allowed, |at, message| {
            found.token(at, message)
        });
    })
}

const WITH_TEXT: [Kind; 8] = [
    Kind::Ident,
    Kind::StringLiteral,
    Kind::CharLiteral,
    Kind::NumInt,
    Kind::NumLong,
    Kind::NumFloat,
    Kind::NumDouble,
    Kind::TextBlockContent,
];

const COMMENTS: [Kind; 4] = [
    Kind::SingleLineComment,
    Kind::BlockCommentBegin,
    Kind::BlockCommentEnd,
    Kind::CommentContent,
];

fn any_tokens(options: &mut Options<'_>, default: &'static str) -> Kinds {
    let kinds = options.any_kinds("tokens", default);
    if COMMENTS.iter().any(|kind| kinds.has(*kind)) {
        options.refuse("tokens");
    }
    kinds
}
