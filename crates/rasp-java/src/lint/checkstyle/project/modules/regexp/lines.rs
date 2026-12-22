use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::Search;

pub(super) fn tab_character(options: &mut Options<'_>) -> Check {
    let each_line = options.flag("eachLine", false);
    Box::new(move |source, found| {
        for (index, (_, text)) in source.lines().enumerate() {
            if let Some(at) = text.find('\t') {
                let at = source.file.line_start(index) + at;
                found.text(
                    u32::try_from(at).unwrap_or(u32::MAX),
                    "Use spaces, not tabs",
                );
                if !each_line {
                    return;
                }
            }
        }
    })
}

pub(super) fn single_line(options: &mut Options<'_>) -> Check {
    build(options, false)
}

pub(super) fn single_line_java(options: &mut Options<'_>) -> Check {
    let ignores_comments = options.flag("ignoreComments", false);
    if options.given("tokens").is_some() {
        options.refuse("tokens");
    }
    build(options, ignores_comments)
}

fn build(options: &mut Options<'_>, ignores_comments: bool) -> Check {
    let search = Search::new(options, "");
    Box::new(move |source, found| {
        let mut count = 0;
        for (index, (line, text)) in source.lines().enumerate() {
            let is_match = if ignores_comments {
                let start = source.file.line_start(index);
                let mut matches = search.pattern.all(text);
                matches.any(|(from, to)| !in_comment(source, start + from, start + to))
            } else {
                search.pattern.finds(text)
            };
            if is_match {
                count += 1;
                if count > search.maximum {
                    found.line(line, search.message.as_str());
                }
            }
        }
        if count < search.minimum {
            found.line(1, search.message.as_str());
        }
    })
}

pub(super) fn in_comment(source: &Source<'_, '_>, start: usize, end: usize) -> bool {
    let comments = &source.file.lexed.comments;
    let index = comments.partition_point(|comment| comment.end as usize <= start);
    comments
        .get(index)
        .is_some_and(|comment| (comment.start as usize) < end)
}
