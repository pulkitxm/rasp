use crate::ast::Ast;
use crate::token::{self, CommentKind, TokenId, TokenKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CommentType {
    Doc,
    Line,
    Block,
    InlineBlock,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct SourceComment<'a> {
    pub text: &'a str,
    pub kind: CommentType,
    pub offset: u32,
}

impl SourceComment<'_> {
    pub fn requires_newline(&self) -> bool {
        self.kind != CommentType::InlineBlock
    }
}

#[derive(Clone, Debug)]
pub(super) struct CommentSequence<'a> {
    comments: Vec<SourceComment<'a>>,
    lines_between: Vec<i64>,
    lines_at_end: i64,
}

impl<'a> CommentSequence<'a> {
    pub const EMPTY: Self = Self {
        comments: Vec::new(),
        lines_between: Vec::new(),
        lines_at_end: 0,
    };

    pub fn is_empty(&self) -> bool {
        self.comments.is_empty()
    }

    pub fn len(&self) -> usize {
        self.comments.len()
    }

    pub fn comments(&self) -> &[SourceComment<'a>] {
        &self.comments
    }

    pub fn requires_newline(&self) -> bool {
        self.comments.iter().any(SourceComment::requires_newline)
    }

    pub fn lines_before(&self, index: usize) -> i64 {
        self.lines_between
            .get(index)
            .copied()
            .unwrap_or(self.lines_at_end)
    }

    pub fn lines_before_next_token(&self) -> i64 {
        self.lines_at_end
    }

    pub fn is_hanging(&self, index: usize) -> bool {
        self.lines_before(index) == 0
            && matches!(
                self.comments[index].kind,
                CommentType::InlineBlock | CommentType::Line
            )
    }

    pub fn is_leading(&self, index: usize) -> bool {
        self.lines_before(index + 1) <= 0 && self.comments[index].kind == CommentType::InlineBlock
    }

    pub fn contains_blank_line(&self) -> bool {
        self.lines_at_end > 1 || self.lines_between.iter().any(|&lines| lines > 1)
    }

    pub fn concatenate(mut self, mut other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        if let Some(first) = other.lines_between.first_mut() {
            *first += self.lines_at_end;
        }
        self.comments.append(&mut other.comments);
        self.lines_between.append(&mut other.lines_between);
        self.lines_at_end = other.lines_at_end;
        self
    }

    pub fn split_at(mut self, index: usize) -> (Self, Self) {
        if index == 0 {
            return (Self::EMPTY, self);
        }
        if index == self.len() {
            return (self, Self::EMPTY);
        }
        let mut rest = Self {
            comments: self.comments.split_off(index),
            lines_between: self.lines_between.split_off(index),
            lines_at_end: self.lines_at_end,
        };
        if let Some(first) = rest.lines_between.first_mut() {
            self.lines_at_end = std::mem::take(first);
        }
        (self, rest)
    }
}

pub(super) struct Comments<'a> {
    ast: &'a Ast,
    taken: Vec<bool>,
}

fn is_doc_line(text: &str) -> bool {
    text.starts_with("///") && !text.starts_with("////")
}

impl<'a> Comments<'a> {
    pub fn new(ast: &'a Ast) -> Self {
        Self {
            ast,
            taken: vec![false; ast.tokens.len()],
        }
    }

    pub fn take_before(&mut self, token: TokenId) -> CommentSequence<'a> {
        if std::mem::replace(&mut self.taken[token.index()], true) {
            CommentSequence::EMPTY
        } else {
            self.sequence_before(token)
        }
    }

    pub fn before(&self, token: TokenId) -> CommentSequence<'a> {
        if !self.ast.has_comments_before(token) || self.taken[token.index()] {
            CommentSequence::EMPTY
        } else {
            self.sequence_before(token)
        }
    }

    fn line(&self, offset: u32) -> i64 {
        self.ast.line(offset) as i64
    }

    fn sequence_before(&self, token: TokenId) -> CommentSequence<'a> {
        let ast = self.ast;
        let token_line = self.line(ast.token(token).offset);
        let previous = ast.token(ast.previous(token));
        let mut previous_line = if previous.kind == TokenKind::ScriptTag {
            token_line
        } else if previous.offset >= ast.token(token).offset && token == ast.first_token {
            1
        } else {
            self.line(previous.end)
        };
        let mut sequence = CommentSequence::EMPTY;
        for (index, comment) in ast.comments_before(token).iter().enumerate() {
            let comment_line = self.line(comment.offset);
            let text = trimmed(ast, comment);
            let mut lines_before = comment_line - previous_line;
            let is_doc = is_doc_line(text);
            if is_doc && index == 0 {
                lines_before = 2;
            }
            let kind = if is_doc || text.starts_with("/**") && text != "/**/" {
                CommentType::Doc
            } else if comment.kind == CommentKind::SingleLine {
                CommentType::Line
            } else if comment_line == previous_line || comment_line == token_line {
                CommentType::InlineBlock
            } else {
                CommentType::Block
            };
            sequence.lines_between.push(lines_before);
            sequence.comments.push(SourceComment {
                text,
                kind,
                offset: comment.offset,
            });
            previous_line = self.line(comment.end);
        }
        sequence.lines_at_end = token_line - previous_line;
        sequence
    }

    pub fn has_newline_between(&self, from: TokenId, to: TokenId) -> bool {
        self.line(self.ast.token(from).end) < self.line(self.ast.token(to).offset)
    }
}

pub(super) fn trimmed<'a>(ast: &'a Ast, comment: &token::Comment) -> &'a str {
    ast.comment_text(comment)
        .trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}
