use oxc_allocator::Allocator;
use oxc_ast::Comment;
use oxc_parser::Source;
use oxc_span::{SourceType, Span};

use super::{Fix, PossibleFixes};

const LINE_ENDS: [char; 4] = ['\n', '\r', '\u{2028}', '\u{2029}'];

pub fn comments_in(source_text: &str, source_type: SourceType) -> Vec<Comment> {
    let allocator = Allocator::default();
    Source::from_str(source_text, source_type, &allocator).parse().program.comments.to_vec()
}

pub fn harms_a_comment(source_text: &str, comments: &[Comment], fix: &Fix) -> bool {
    writes_behind_a_line_comment(source_text, comments, fix)
        || loses_a_comment(source_text, comments, fix)
}

impl PossibleFixes {
    #[must_use]
    pub fn keeping_comments(self, source_text: &str, comments: &[Comment]) -> Self {
        let harms = |fix: &Fix| harms_a_comment(source_text, comments, fix);
        match self {
            Self::Single(fix) if harms(&fix) => Self::None,
            Self::Multiple(fixes) if fixes.first().is_some_and(harms) => Self::None,
            Self::Multiple(mut fixes) => {
                fixes.retain(|fix| !harms(fix));
                Self::Multiple(fixes)
            }
            fixes => fixes,
        }
    }
}

fn line(text: &str) -> &str {
    text.split(LINE_ENDS).next().unwrap_or_default().trim_end()
}

fn writes_behind_a_line_comment(source_text: &str, comments: &[Comment], fix: &Fix) -> bool {
    let behind_it = comments.partition_point(|comment| comment.span.start <= fix.span.end);
    let written_again = comments
        .get(behind_it)
        .filter(|comment| fix.content.contains(comment.span.source_text(source_text)));
    let touched: Vec<Span> = comments[..behind_it]
        .iter()
        .rev()
        .take_while(|comment| comment.span.end >= fix.span.start)
        .chain(written_again)
        .filter(|comment| comment.is_line())
        .map(|comment| comment.span)
        .collect();
    if touched.is_empty() {
        return false;
    }
    let behind = line(&source_text[fix.span.end as usize..]);
    let written = format!("{}{behind}", fix.content);
    let continues_a_comment = touched.iter().any(|comment| {
        comment.start < fix.span.start
            && (comment.end == fix.span.start || comment.end < fix.span.end)
    });
    if continues_a_comment && !line(&written).is_empty() {
        return true;
    }
    let texts: Vec<&str> =
        touched.iter().map(|comment| comment.source_text(source_text).trim_end()).collect();
    let followed_by_code = |text: &str| {
        texts
            .iter()
            .flat_map(|comment| text.match_indices(comment))
            .filter(|(at, _)| !texts.contains(&line(&text[*at..])))
            .count()
    };
    let start = touched.iter().map(|comment| comment.start).fold(fix.span.start, u32::min);
    let old = &source_text[start as usize..fix.span.end as usize + behind.len()];
    followed_by_code(&written) > followed_by_code(old)
}

fn loses_a_comment(source_text: &str, comments: &[Comment], fix: &Fix) -> bool {
    let first = comments.partition_point(|comment| comment.span.start < fix.span.start);
    let inside: Vec<Span> = comments[first..]
        .iter()
        .map(|comment| comment.span)
        .take_while(|span| span.start < fix.span.end)
        .filter(|span| span.end <= fix.span.end)
        .collect();
    if inside.is_empty() {
        return false;
    }
    let without_indentation =
        |text: &str| text.lines().map(str::trim).collect::<Vec<_>>().join("\n");
    let kept = without_indentation(&fix.content);
    let comments: Vec<String> =
        inside.iter().map(|span| without_indentation(span.source_text(source_text))).collect();
    let mut rest = kept.as_str();
    let are_in_order = comments
        .iter()
        .all(|text| rest.split_once(text.as_str()).map(|(_, after)| rest = after).is_some());
    if are_in_order {
        return false;
    }
    let lost = comments.iter().any(|text| {
        let before = comments.iter().filter(|other| *other == text);
        kept.matches(text.as_str()).count() < before.count()
    });
    let mut start = fix.span.start;
    lost && inside.iter().map(|span| (span.start, span.end)).chain([(fix.span.end, 0)]).any(
        |(end, next)| {
            let code = Span::new(start, end).source_text(source_text);
            start = next;
            !code.trim().is_empty()
        },
    )
}
