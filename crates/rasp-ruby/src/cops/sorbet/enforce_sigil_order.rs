use super::sigil::{is_sigil, leading_comments};
use crate::cop::{Cop, CopDef, Cx};
use crate::rewriter::Corrector;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(EnforceSigilOrder),
    ..CopDef::new("Sorbet/EnforceSigilOrder")
};

crate::regexes! {
    CODING = r"#\s+(en)?coding:";
    INDENT = r"#\s+warn_indent:";
    FROZEN = r"#\s+frozen_string_literal:";
}

const MESSAGE: &str = "Magic comments should be in the following order: encoding, typed, \
                       warn_indent, frozen_string_literal.";

struct EnforceSigilOrder;

fn positions(comment: &str) -> impl Iterator<Item = usize> {
    let matches = [
        CODING.is_match(comment),
        is_sigil(comment),
        INDENT.is_match(comment),
        FROZEN.is_match(comment),
    ];
    (0..matches.len()).filter(move |position| matches[*position])
}

fn unique_in_order(positions: impl Iterator<Item = usize>) -> Vec<usize> {
    let mut unique = Vec::new();
    for position in positions {
        if !unique.contains(&position) {
            unique.push(position);
        }
    }
    unique
}

fn is_ordered(comments: &[Range<'_>]) -> bool {
    let first = comments
        .iter()
        .filter_map(|comment| positions(comment.source()).next());
    let all = comments
        .iter()
        .flat_map(|comment| positions(comment.source()));
    let mut expected = unique_in_order(all);
    expected.sort_unstable();
    unique_in_order(first) == expected
}

fn sort<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, comments: &[Range<'a>]) {
    let is_movable = |comment: &Range<'a>| {
        !comment.source().starts_with("=begin") && positions(comment.source()).count() == 1
    };
    if !comments.iter().all(is_movable) {
        return;
    }
    let mut sorted = comments.to_vec();
    sorted.sort_by_key(|comment| positions(comment.source()).next());
    for (comment, expected) in comments.iter().zip(sorted) {
        fix.replace(*comment, expected.source());
    }
    for pair in comments.windows(2) {
        for line in pair[0].line() + 1..pair[1].line() {
            if cx.line(line).is_empty() {
                let start = cx.src.line_start(line);
                fix.remove(cx.range(start, start + 1));
            }
        }
    }
}

impl<'a> Cop<'a> for EnforceSigilOrder {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let is_magic = |comment: &Range<'a>| positions(comment.source()).next().is_some();
        let comments: Vec<_> = leading_comments(cx).filter(is_magic).collect();
        if is_ordered(&comments) {
            return;
        }
        for comment in &comments {
            cx.add(*comment, MESSAGE, |fix| sort(cx, fix, &comments));
        }
    }
}
