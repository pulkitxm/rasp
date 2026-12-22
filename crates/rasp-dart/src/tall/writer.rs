use crate::ast::{Ast, NodeId, NodeList};
use crate::token::{TokenId, TokenKind};

use super::comments::{CommentSequence, Comments, SourceComment};
use super::contents::ExpressionContents;
use super::list_builder::ListBuilder;
use super::piece::{Code, Commas, Comment, FormatToggle, Kind, ListStyle, PieceId, Pieces, Slice};
use super::sequence_builder::SequenceBuilder;
use super::state::Whitespace;
use super::style::Style;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Context {
    None,
    Assignment,
    CascadeTarget,
    ConditionalBranch,
    ForLoopVariable,
    NamedExpression,
    MultilineStringInterpolation,
    SwitchExpressionCase,
}

pub(super) struct Visitor<'a> {
    pub ast: &'a Ast,
    pub style: Style,
    pub pieces: Pieces,
    pub comments: Comments<'a>,
    pub contents: ExpressionContents,
    pub context: Context,
    pub error: Option<String>,
    stack: Vec<PieceId>,
    previous_code: Option<PieceId>,
    current_code: Option<(PieceId, bool)>,
    pending_space: bool,
}

impl<'a> Visitor<'a> {
    pub fn new(ast: &'a Ast, style: Style) -> Self {
        Self {
            ast,
            style,
            pieces: Pieces::with_capacity(ast.source.len(), ast.tokens.len()),
            comments: Comments::new(ast),
            contents: ExpressionContents::default(),
            context: Context::None,
            error: None,
            stack: Vec::new(),
            previous_code: None,
            current_code: None,
            pending_space: false,
        }
    }

    pub fn fail(&mut self, message: impl Into<String>) {
        self.error.get_or_insert_with(|| message.into());
    }

    pub fn list(&self, list: NodeList) -> &'a [NodeId] {
        self.ast.list(list)
    }

    pub fn add_piece(&mut self, kind: Kind) {
        let piece = self.pieces.add(kind);
        self.add(piece);
    }

    pub fn token(&mut self, token: impl Into<Option<TokenId>>) {
        self.write_token(token.into(), false);
    }

    pub fn soft_token(&mut self, token: impl Into<Option<TokenId>>) {
        self.write_token(token.into(), true);
    }

    fn write_token(&mut self, token: Option<TokenId>, soft: bool) {
        let Some(token) = token else {
            return;
        };
        let soft = soft && self.style.uses_soft_overflow();
        match self.current_code {
            Some((code, is_soft)) if is_soft == soft && !self.ast.has_comments_before(token) => {
                if std::mem::take(&mut self.pending_space) {
                    self.pieces.append_text(code, " ");
                }
                self.pieces.append_text(code, self.ast.lexeme(token));
            }
            _ => {
                self.flush_space();
                let code = self.code_piece(token, None, soft);
                self.stack.push(code);
                self.current_code = Some((code, soft));
            }
        }
    }

    pub fn multiline_token(&mut self, token: TokenId, soft: bool) {
        let comments = self.comments.before(token);
        let leading_comments = self.split_comments(&comments, token);
        let text = self.pieces.multiple_lines(self.ast.lexeme(token));
        let piece = self.pieces.add(Kind::Code(Box::new(Code {
            text,
            soft: soft && self.style.uses_soft_overflow(),
            leading_comments,
            hanging_comments: Vec::new(),
        })));
        self.previous_code = Some(piece);
        self.add(piece);
    }

    pub fn space(&mut self) {
        self.pending_space = true;
    }

    pub fn modifier(&mut self, keyword: impl Into<Option<TokenId>>) {
        let keyword = keyword.into();
        if keyword.is_some() {
            self.token(keyword);
            self.space();
        }
    }

    pub fn modifiers(&mut self, keywords: &[Option<TokenId>]) {
        for &keyword in keywords {
            self.modifier(keyword);
        }
    }

    pub fn visit(&mut self, node: impl Into<Option<NodeId>>) {
        self.visit_in(node, Context::None);
    }

    pub fn visit_in(&mut self, node: impl Into<Option<NodeId>>, context: Context) {
        if let Some(node) = node.into() {
            self.visit_node(node, context);
        }
    }

    pub fn visit_after_space(&mut self, node: Option<NodeId>) {
        if node.is_some() {
            self.space();
            self.visit(node);
        }
    }

    pub fn add(&mut self, piece: PieceId) {
        self.flush_space();
        self.stack.push(piece);
        self.current_code = None;
    }

    fn flush_space(&mut self) {
        if std::mem::take(&mut self.pending_space) {
            let space = self.pieces.add(Kind::Space);
            self.stack.push(space);
        }
    }

    pub fn build(&mut self, write: impl FnOnce(&mut Self)) -> PieceId {
        self.flush_space();
        self.current_code = None;
        let start = self.stack.len();
        write(self);
        self.flush_space();
        self.current_code = None;
        let built = &self.stack[start..];
        let piece = if let [piece] = built {
            *piece
        } else {
            let slice = self.pieces.slice(built);
            self.pieces.add(Kind::Adjacent(slice))
        };
        self.stack.truncate(start);
        piece
    }

    pub fn build_with_metadata(
        &mut self,
        metadata: NodeList,
        inline: bool,
        write: impl FnOnce(&mut Self),
    ) -> PieceId {
        self.flush_space();
        self.current_code = None;
        let annotations = self.list(metadata);
        let Some(&last) = annotations.last() else {
            return self.build(write);
        };
        let mut leading: Vec<PieceId> = annotations
            .iter()
            .map(|&annotation| self.node_piece(annotation))
            .collect();
        let next = self.ast.next(self.ast.end(last));
        let comments = self.take_comments_before(next);
        leading.extend_from_slice(self.pieces.list(comments));
        let content = self.build(write);
        if inline {
            let mut list = ListBuilder::new(ListStyle {
                space_when_unsplit: true,
                ..ListStyle::commas(Commas::None)
            });
            for piece in leading {
                list.add(piece);
            }
            list.add(content);
            list.build(self, false, true)
        } else {
            let mut sequence = SequenceBuilder::default();
            for piece in leading {
                sequence.add(piece);
            }
            sequence.add(content);
            sequence.build(self, true)
        }
    }

    pub fn with_metadata(
        &mut self,
        metadata: NodeList,
        inline: bool,
        write: impl FnOnce(&mut Self),
    ) {
        if metadata.is_empty() {
            write(self);
        } else {
            let piece = self.build_with_metadata(metadata, inline, write);
            self.add(piece);
        }
    }

    pub fn token_piece(&mut self, token: TokenId) -> PieceId {
        self.code_piece(token, None, false)
    }

    pub fn soft_token_piece(&mut self, token: TokenId) -> PieceId {
        self.code_piece(token, None, true)
    }

    pub fn token_piece_after(&mut self, token: TokenId, discarded: Option<TokenId>) -> PieceId {
        self.code_piece(token, discarded, false)
    }

    pub fn token_piece_with_comma(&mut self, token: TokenId) -> PieceId {
        let piece = self.token_piece(token);
        self.with_comma_after(piece, token)
    }

    pub fn with_comma_after(&mut self, piece: PieceId, last: TokenId) -> PieceId {
        let next = self.ast.next(last);
        if self.ast.kind(next) != TokenKind::Comma {
            return piece;
        }
        let comma = self.token_piece(next);
        let slice = self.pieces.slice(&[piece, comma]);
        self.pieces.add(Kind::Adjacent(slice))
    }

    fn code_piece(&mut self, token: TokenId, discarded: Option<TokenId>, soft: bool) -> PieceId {
        let mut comments = self.comments.before(token);
        if let Some(discarded) = discarded {
            comments = self.comments.before(discarded).concatenate(comments);
        }
        let leading_comments = self.split_comments(&comments, token);
        let text = self.pieces.single_line(self.ast.lexeme(token));
        let piece = self.pieces.add(Kind::Code(Box::new(Code {
            text,
            soft: soft && self.style.uses_soft_overflow(),
            leading_comments,
            hanging_comments: Vec::new(),
        })));
        self.previous_code = Some(piece);
        piece
    }

    pub fn comment_piece(&mut self, comment: &SourceComment<'a>) -> PieceId {
        self.comment_piece_before(comment, Whitespace::None)
    }

    fn comment_piece_before(
        &mut self,
        comment: &SourceComment<'a>,
        trailing: Whitespace,
    ) -> PieceId {
        let enable = match comment.text {
            "// dart format off" => Some(false),
            "// dart format on" => Some(true),
            _ => None,
        };
        let toggle = enable.map(|enable| FormatToggle {
            enable,
            source_offset: comment.offset + comment.text.len() as u32,
        });
        let text = self.pieces.multiple_lines(comment.text);
        self.pieces.add(Kind::Comment(Box::new(Comment {
            text,
            soft: self.style.uses_soft_overflow(),
            trailing,
            toggle,
        })))
    }

    pub fn take_comments_before(&mut self, token: TokenId) -> Slice {
        let comments = self.comments.take_before(token);
        self.split_comments(&comments, token)
    }

    pub fn hoist_leading_comments(
        &mut self,
        first_token: TokenId,
        build: impl FnOnce(&mut Self) -> PieceId,
    ) {
        let comments = self.take_comments_before(first_token);
        let piece = build(self);
        let piece = self.with_leading_comments(comments, piece);
        self.add(piece);
    }

    pub fn with_leading_comments(&mut self, comments: Slice, piece: PieceId) -> PieceId {
        if comments.len() > 0 {
            self.pieces.add(Kind::LeadingComment { comments, piece })
        } else {
            piece
        }
    }

    fn split_comments(&mut self, comments: &CommentSequence<'a>, token: TokenId) -> Slice {
        if comments.is_empty() {
            return Slice::default();
        }
        let mut leading = Vec::new();
        for (index, comment) in comments.comments().iter().enumerate() {
            let trailing = if comment.requires_newline() {
                Whitespace::Newline
            } else if matches!(
                self.ast.kind(token),
                TokenKind::CloseBracket
                    | TokenKind::CloseBrace
                    | TokenKind::Comma
                    | TokenKind::Semicolon
            ) {
                Whitespace::None
            } else {
                Whitespace::Space
            };
            let piece = self.comment_piece_before(comment, trailing);
            match self.previous_code {
                Some(code) if leading.is_empty() && comments.is_hanging(index) => {
                    if let Kind::Code(code) = self.pieces.kind_mut(code) {
                        code.hanging_comments.push(piece);
                    }
                }
                _ => leading.push(piece),
            }
        }
        self.pieces.slice(&leading)
    }

    pub fn node_piece(&mut self, node: NodeId) -> PieceId {
        self.node_piece_in(node, Context::None)
    }

    pub fn node_piece_in(&mut self, node: NodeId, context: Context) -> PieceId {
        self.build(|v| v.visit_node(node, context))
    }

    pub fn node_piece_with_comma(&mut self, node: NodeId, context: Context) -> PieceId {
        let piece = self.node_piece_in(node, context);
        self.with_comma_after(piece, self.ast.end(node))
    }
}
