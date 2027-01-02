use rustc_hash::FxHashMap;

use indexmap::IndexMap;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::tokens::Token;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Begin],
    autocorrect: true,
    incompatible: &[
        "Style/MethodCallWithArgsParentheses",
        "Style/SingleLineMethods",
        "Style/SuperWithArgsParentheses",
    ],
    make: |_| Box::<Semicolon<'_>>::default(),
    ..CopDef::new("Style/Semicolon")
};

const MESSAGE: &str = "Do not use semicolons to terminate expressions.";

#[derive(Default)]
struct Semicolon<'a> {
    semicolons: Option<FxHashMap<usize, Vec<Range<'a>>>>,
    heredoc_ends: Option<FxHashMap<usize, usize>>,
}

fn semicolon_and_previous(tokens: &[Token]) -> Option<(Token, Option<Token>)> {
    let from_end = |index: usize| {
        tokens
            .len()
            .checked_sub(index)
            .and_then(|at| tokens.get(at))
            .copied()
    };
    let at = |index: usize| tokens.get(index).copied();
    let is_semicolon = |token: Option<Token>| token.is_some_and(|t| t.is_semicolon());
    let is = |token: Option<Token>, kind: &str| token.is_some_and(|t| t.is(kind));
    let position = if is_semicolon(from_end(1)) {
        return from_end(1).map(|token| (token, from_end(2)));
    } else if is_semicolon(at(0)) {
        at(0)
    } else if from_end(2).is_some_and(|t| t.is_right_curly_brace()) && is_semicolon(from_end(3)) {
        from_end(3)
    } else if (at(1).is_some_and(|t| t.is_left_curly_brace()) || is(at(1), "tSTRING_DBEG"))
        && is_semicolon(at(2))
    {
        at(2)
    } else if is(at(2), "tLAMBEG") && is_semicolon(at(3)) {
        at(3)
    } else if is(from_end(3), "tSTRING_DEND") && is_semicolon(from_end(4)) {
        from_end(4)
    } else {
        None
    };
    position.map(|token| (token, Some(token)))
}

fn tokens_by_line(cx: &Cx<'_>) -> Vec<Vec<Token>> {
    let mut lines: Vec<(usize, Vec<Token>)> = Vec::new();
    let mut index_of = rustc_hash::FxHashMap::default();
    for token in cx.lexed_tokens() {
        let line = cx.token_line(token);
        let index = *index_of.entry(line).or_insert_with(|| {
            lines.push((line, Vec::new()));
            lines.len() - 1
        });
        lines[index].1.push(*token);
    }
    lines.into_iter().map(|(_, tokens)| tokens).collect()
}

fn overlapping<'a>(
    cx: &Cx<'a>,
    range: Range<'a>,
    matches: fn(Node<'a>) -> bool,
) -> Option<Node<'a>> {
    cx.root?
        .each_node()
        .find(|node| matches(*node) && node.range().overlaps(range))
}

fn parenthesize_arguments<'a>(fix: &mut Corrector<'a>, hash: Node<'a>) -> Option<()> {
    let call = hash.parent()?;
    let selector = if call.is_any(&[Kind::Super, Kind::Yield]) {
        call.loc_keyword()
    } else if call.is_any_def() {
        call.loc_name()
    } else {
        call.loc_selector()
    }?;
    let first = call.first_argument()?;
    fix.replace(selector.end().join(first.range().begin()), "(");
    fix.insert_after(call.last_argument()?, ")");
    Some(())
}

fn correct_terminator<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, previous: Option<Token>) {
    let Some(previous) = previous else {
        return;
    };
    let range = previous.range(cx.src);
    if previous.is_regexp_dots() {
        if let Some(node) = overlapping(cx, range, |node| node.kind().is_range()) {
            fix.wrap(node, "(", ")");
        }
    } else if previous.is("tLABEL") {
        let pair = overlapping(cx, range, |node| {
            node.is(Kind::Pair) && node.is_value_omission()
        });
        if let Some(hash) = pair.and_then(Node::parent)
            && parenthesize_arguments(fix, hash).is_none()
        {
            cx.abort();
        }
    }
}

fn first_heredoc_ends(cx: &Cx<'_>) -> FxHashMap<usize, usize> {
    let mut ends = FxHashMap::default();
    let nodes = cx.root.into_iter().flat_map(Node::descendants);
    for heredoc in nodes.filter(|node| node.is_heredoc()) {
        let end = heredoc.end_pos();
        let first = ends.entry(heredoc.first_line()).or_insert(end);
        *first = end.min(*first);
    }
    ends
}

fn semicolons_by_line<'a>(cx: &Cx<'a>) -> FxHashMap<usize, Vec<Range<'a>>> {
    let mut lines: FxHashMap<_, Vec<_>> = FxHashMap::default();
    for token in cx
        .lexed_tokens()
        .iter()
        .filter(|token| token.is_semicolon())
    {
        let ranges = lines.entry(cx.token_line(token)).or_default();
        ranges.push(token.range(cx.src));
    }
    lines
}

fn shared_lines(node: Node<'_>) -> Vec<usize> {
    let mut lines: IndexMap<usize, usize> = IndexMap::new();
    for child in node.child_nodes() {
        *lines.entry(child.last_line()).or_default() += 1;
    }
    let shared = lines.into_iter().filter(|(_, count)| *count > 1);
    shared.map(|(line, _)| line).collect()
}

impl<'a> Cop<'a> for Semicolon<'a> {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        if cx.root.is_none() || !cx.src.raw.contains(';') {
            return;
        }
        for tokens in tokens_by_line(cx) {
            let Some((semicolon, previous)) = semicolon_and_previous(&tokens) else {
                continue;
            };
            let range = semicolon.range(cx.src);
            cx.add(range, MESSAGE, |fix| {
                correct_terminator(cx, fix, previous);
                fix.remove(range);
            });
        }
    }

    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if cx.config.truthy("AllowAsExpressionSeparator")
            || node.child_count() < 2
            || !node.source().contains(';')
        {
            return;
        }
        let semicolons = self
            .semicolons
            .get_or_insert_with(|| semicolons_by_line(cx));
        let heredoc_ends = self
            .heredoc_ends
            .get_or_insert_with(|| first_heredoc_ends(cx));
        for line in shared_lines(node) {
            for &range in semicolons.get(&line).into_iter().flatten() {
                let end = heredoc_ends.get(&range.line());
                let is_after_heredoc = end.is_some_and(|end| *end <= range.begin_pos());
                cx.add(range, MESSAGE, |fix| {
                    if !is_after_heredoc {
                        fix.replace(range, "\n");
                    }
                });
            }
        }
    }
}
