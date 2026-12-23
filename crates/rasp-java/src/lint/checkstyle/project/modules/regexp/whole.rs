use super::super::super::Check;
use super::super::super::options::Options;
use super::lines::in_comment;
use super::message;
use super::multiline::line;

pub(super) fn build(options: &mut Options<'_>) -> Check {
    let pattern = options.pattern_with("format", "^$", "m");
    let is_illegal = options.flag("illegalPattern", false);
    let ignores_comments = options.flag("ignoreComments", false);
    let errors = options.number("errorLimit", 100);
    let duplicates = match options.given("duplicateLimit").map(str::trim) {
        None => None,
        Some(text)
            if text
                .strip_prefix('-')
                .is_some_and(|rest| rest.parse::<usize>().is_ok()) =>
        {
            None
        }
        Some(_) => Some(options.number("duplicateLimit", 0)),
    };
    let message = message(options, "The text breaks the rule for the pattern");
    Box::new(move |source, found| {
        let text = source.file.source;
        let comments = &source.file.lexed.comments;
        let starts_with_comment = comments.first().is_some_and(|comment| comment.start == 0);
        let mut count = 0;
        let mut reported = 0;
        for (start, end) in pattern.all(text) {
            let is_comment = end == 0 && starts_with_comment || in_comment(source, start, end);
            if ignores_comments && is_comment {
                continue;
            }
            count += 1;
            let is_wrong = is_illegal || duplicates.is_some_and(|limit| count > limit + 1);
            if is_wrong && reported < errors {
                reported += 1;
                found.line(line(source, start), message.as_str());
                if reported == errors {
                    break;
                }
            }
        }
        if !is_illegal && count == 0 {
            found.line(1, message.as_str());
        }
    })
}
