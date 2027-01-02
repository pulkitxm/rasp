use std::cell::OnceCell;
use std::path::Path;
use std::slice::SliceIndex;

use rustc_hash::FxHashMap;

use super::written::{Formatter, Written};
use crate::operators::fold_all;
use crate::syntax::{
    SourceFileSyntax, Syntax, SyntaxKind, SyntaxNode, SyntaxNodeOfKind, TokenSyntax, Trivia,
    TriviaPiece,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Location {
    pub line: usize,
    pub character: Option<usize>,
}

#[derive(Clone, Copy, Debug)]
pub struct Line<'a> {
    pub number: usize,
    pub start: usize,
    pub text: &'a str,
}

impl Line<'_> {
    pub const fn end(&self) -> usize {
        self.start + self.text.len()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Comment<'a> {
    pub start: usize,
    pub piece: TriviaPiece<'a>,
    pub text: &'a str,
}

impl Comment<'_> {
    pub const fn end(&self) -> usize {
        self.start + self.text.len()
    }
}

pub struct File<'a> {
    pub path: &'a Path,
    pub source: &'a str,
    pub root: SourceFileSyntax<'a>,
    pub lines: Vec<Line<'a>>,
    pub comments: Vec<Comment<'a>>,
    pub tokens: Vec<TokenSyntax<'a>>,
    pub written: Written<'a>,
    nodes: FxHashMap<SyntaxKind, Vec<Syntax<'a>>>,
    folded: OnceCell<(Syntax<'a>, FxHashMap<SyntaxKind, Vec<Syntax<'a>>>)>,
}

impl<'a> File<'a> {
    pub fn new(
        path: &'a Path,
        source: &'a str,
        root: SourceFileSyntax<'a>,
        formatter: &'a Formatter<'a>,
    ) -> Self {
        let mut nodes = FxHashMap::default();
        collect(*root, &mut nodes);
        let tokens: Vec<TokenSyntax<'a>> = nodes
            .remove(&SyntaxKind::Token)
            .unwrap_or_default()
            .into_iter()
            .map(TokenSyntax::cast_unchecked)
            .collect();
        Self {
            path,
            source,
            root,
            lines: lines(source),
            comments: comments(&tokens),
            tokens,
            written: Written::new(source, formatter),
            nodes,
            folded: OnceCell::new(),
        }
    }

    pub fn nodes<T: SyntaxNodeOfKind<'a>>(&self) -> impl Iterator<Item = T> {
        nodes_of(&self.nodes)
    }

    pub fn folded_root(&self) -> Syntax<'a> {
        self.folded().0
    }

    pub fn folded_nodes<T: SyntaxNodeOfKind<'a>>(&self) -> impl Iterator<Item = T> {
        nodes_of(&self.folded().1)
    }

    fn folded(&self) -> &(Syntax<'a>, FxHashMap<SyntaxKind, Vec<Syntax<'a>>>) {
        self.folded.get_or_init(|| {
            let root = fold_all(*self.root);
            let mut nodes = FxHashMap::default();
            collect(root, &mut nodes);
            (root, nodes)
        })
    }

    pub fn line_number(&self, position: usize) -> usize {
        self.lines
            .partition_point(|line| line.start <= position)
            .max(1)
    }

    pub fn line_start(&self, position: usize) -> usize {
        self.lines
            .get(self.line_number(position) - 1)
            .map_or(0, |line| line.start)
    }

    pub fn line_end(&self, position: usize) -> usize {
        self.lines
            .get(self.line_number(position) - 1)
            .map_or(position, Line::end)
    }

    pub fn indentation(&self, position: usize) -> &'a str {
        let line = self.lines.get(self.line_number(position) - 1);
        let text = line.map_or("", |line| line.text);
        text.split(|character| !matches!(character, ' ' | '\t'))
            .next()
            .unwrap_or_default()
    }

    pub fn location(&self, position: usize) -> Location {
        let line = self.line_number(position);
        let start = self.lines.get(line - 1).map_or(0, |line| line.start);
        Location {
            line,
            character: Some(self.part(start..position).encode_utf16().count() + 1),
        }
    }

    pub fn part(&self, range: impl SliceIndex<str, Output = str>) -> &'a str {
        self.source.get(range).unwrap_or_else(|| {
            self.root.arena().report_broken_tree();
            ""
        })
    }

    pub fn text(&self, node: Syntax<'_>) -> &'a str {
        self.source
            .get(node.start_position()..node.end_position_before_trailing_trivia())
            .unwrap_or_default()
    }

    pub fn comments_between(&self, start: usize, end: usize) -> &[Comment<'a>] {
        let first = self
            .comments
            .partition_point(|comment| comment.start < start);
        let last = self.comments.partition_point(|comment| comment.start < end);
        self.comments.get(first..last).unwrap_or_default()
    }
}

pub fn end_of_blanks(source: &str, position: usize) -> usize {
    let rest = source.get(position..).unwrap_or_default().bytes();
    position + rest.take_while(|byte| matches!(byte, b' ' | b'\t')).count()
}

fn nodes_of<'a, T: SyntaxNodeOfKind<'a>>(
    nodes: &FxHashMap<SyntaxKind, Vec<Syntax<'a>>>,
) -> impl Iterator<Item = T> {
    nodes
        .get(&T::KIND)
        .into_iter()
        .flatten()
        .map(|node| T::cast_unchecked(*node))
}

fn collect<'a>(node: Syntax<'a>, nodes: &mut FxHashMap<SyntaxKind, Vec<Syntax<'a>>>) {
    nodes.entry(node.kind()).or_default().push(node);
    for child in node.children() {
        collect(child, nodes);
    }
}

fn lines(source: &str) -> Vec<Line<'_>> {
    let mut start = 0;
    source
        .split(['\n', '\r'])
        .zip(1..)
        .map(|(text, number)| {
            let line = Line {
                number,
                start,
                text,
            };
            start += text.len() + 1;
            line
        })
        .collect()
}

fn comments<'a>(tokens: &[TokenSyntax<'a>]) -> Vec<Comment<'a>> {
    let mut found = Vec::new();
    for token in tokens {
        let raw = token.raw_token();
        push_comments(raw.leading, token.position(), &mut found);
        push_comments(
            raw.trailing,
            token.end_position_before_trailing_trivia(),
            &mut found,
        );
    }
    found
}

fn push_comments<'a>(trivia: Trivia<'a>, start: usize, found: &mut Vec<Comment<'a>>) {
    let mut position = start;
    for piece in trivia {
        if let Some(text) = piece.comment_text() {
            found.push(Comment {
                start: position,
                piece: *piece,
                text,
            });
        }
        position += piece.byte_len();
    }
}
