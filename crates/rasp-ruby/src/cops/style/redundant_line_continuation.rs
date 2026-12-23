use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::reparse::{Reparse, Tree};
use crate::source::{Range, RubyStr};
use crate::tokens::Token;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(RedundantLineContinuation),
    ..CopDef::new("Style/RedundantLineContinuation")
};

struct RedundantLineContinuation;

const MSG: &str = "Redundant line continuation.";

fn bisect(tokens: &[Token], is_reached: impl Fn(&Token) -> bool) -> Option<usize> {
    let (mut low, mut high) = (0, tokens.len());
    while low < high {
        let middle = usize::midpoint(low, high);
        if is_reached(&tokens[middle]) {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    (low < tokens.len()).then_some(low)
}

fn is_in_variable_name<'a>(cx: &Cx<'a>, range: Range<'a>) -> bool {
    let begin = range.begin_pos();
    bisect(cx.tokens, |token| token.end as usize > begin)
        .map(|index| &cx.tokens[index])
        .is_some_and(|token| token.is("tGVAR") && (token.begin as usize) < begin)
}

fn is_within_any<'a>(sorted: &[Range<'a>], range: Range<'a>) -> bool {
    let next = sorted.partition_point(|other| other.end_pos() <= range.begin_pos());
    sorted.get(next).is_some_and(|other| other.overlaps(range))
}

fn is_string_concatenation<'a>(cx: &Cx<'a>, range: Range<'a>) -> bool {
    let (begin, end) = (range.begin_pos(), range.end_pos());
    let before = bisect(cx.tokens, |token| token.end as usize > begin)
        .and_then(|index| index.checked_sub(1))
        .map(|index| &cx.tokens[index]);
    let after =
        bisect(cx.tokens, |token| token.begin as usize >= end).map(|index| &cx.tokens[index]);
    before.is_some_and(|token| {
        (token.is("tSTRING") || token.is("tSTRING_END"))
            && token.range(cx.src).last_line() == range.line()
    }) && after.is_some_and(|token| {
        (token.is("tSTRING") || token.is("tSTRING_BEG")) && cx.token_line(token) == range.line() + 1
    })
}

fn is_before_blank_line_in_chain<'a>(cx: &Cx<'a>, range: Range<'a>) -> bool {
    let line = range.source_line().strip_ws();
    (line.starts_with('.') || line.starts_with("&."))
        && cx.line(range.line() + 1).strip_ws().is_empty()
}

fn candidates<'a>(cx: &Cx<'a>, code: Range<'a>) -> Vec<Range<'a>> {
    let mut contents: Vec<_> = cx
        .lexed_tokens()
        .iter()
        .filter(|token| token.is("tSTRING") || token.is("tSTRING_CONTENT"))
        .map(|token| token.range(cx.src))
        .collect();
    contents.extend(cx.comments.iter().map(|comment| comment.range));
    contents.sort_by_key(|content| content.begin_pos());
    let offset = cx.src.byte(code.begin_pos());
    code.source()
        .match_indices("\\\n")
        .map(|(index, _)| {
            let begin = cx.src.char_pos(offset + index);
            cx.range(begin, begin + 2)
        })
        .filter(|&range| {
            !is_in_variable_name(cx, range)
                && !is_string_concatenation(cx, range)
                && !is_within_any(&contents, range)
                && !is_before_blank_line_in_chain(cx, range)
        })
        .collect()
}

fn trailing_continuation<'a>(cx: &Cx<'a>, code: Range<'a>) -> Option<Range<'a>> {
    let line = cx.src.line_range(code.last_line());
    line.source()
        .ends_with('\\')
        .then(|| line.with_begin(line.end_pos() - 1))
        .filter(|&range| {
            cx.comments
                .iter()
                .all(|comment| !comment.range.overlaps(range))
        })
}

impl<'a> Cop<'a> for RedundantLineContinuation {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let Some(code) = cx.root.map(Node::range) else {
            return;
        };
        let mut reparse =
            Reparse::new(str::to_owned, |kind, children| Tree::Node(kind, children)).of_any_size();
        let candidates = candidates(cx, code);
        for range in reparse.verified(cx, &candidates, |fix, range| fix.remove_leading(range, 1)) {
            cx.add(range, MSG, |fix| fix.remove_leading(range, 1));
        }
        let trailing: Vec<_> = trailing_continuation(cx, code).into_iter().collect();
        for range in reparse.verified(cx, &trailing, |fix, range| fix.remove_leading(range, 1)) {
            cx.add(range, MSG, |fix| fix.remove_trailing(range, 1));
        }
    }
}
