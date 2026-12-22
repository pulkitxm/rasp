use crate::ast::{Ast, Node, NodeId};
use crate::ext::BlockFormat;
use crate::token::{TokenId, TokenKind};

use super::comments::{CommentSequence, CommentType, SourceComment};
use super::piece::{Commas, Kind, List, ListElement, ListStyle, PieceId};
use super::state::{LIST_ELEMENT_COMMA, SPLIT, UNSPLIT};
use super::writer::Visitor;

#[derive(Default)]
struct Element {
    leading_comments: Vec<PieceId>,
    content: Option<PieceId>,
    hanging_comments: Vec<PieceId>,
    comments_before_delimiter: usize,
    delimiter: &'static str,
    allow_newlines_when_unsplit: bool,
    indent_when_block_formatted: bool,
    blank_after: bool,
}

pub(super) struct ListBuilder<'a> {
    style: ListStyle,
    left_bracket: Option<PieceId>,
    elements: Vec<Element>,
    right_bracket: Option<PieceId>,
    must_split: bool,
    leading_comments: Vec<PieceId>,
    comments_before_comma: CommentSequence<'a>,
}

struct SplitComments<'a> {
    inline: CommentSequence<'a>,
    hanging: CommentSequence<'a>,
    separate: CommentSequence<'a>,
    leading: CommentSequence<'a>,
}

enum Candidate {
    None,
    One(usize),
    Many,
}

impl Candidate {
    fn add(&mut self, index: usize) {
        *self = match self {
            Self::One(_) => Self::Many,
            Self::None | Self::Many => Self::One(index),
        };
    }
}

fn candidate_block_argument(ast: &Ast, arguments: &[NodeId]) -> Option<usize> {
    let mut function = Candidate::None;
    let mut collection = Candidate::None;
    for (index, &argument) in arguments.iter().enumerate() {
        match ast.argument_block_format(argument) {
            BlockFormat::Function => function.add(index),
            BlockFormat::Collection => collection.add(index),
            _ => {}
        }
    }
    match (function, collection) {
        (Candidate::One(index), _) | (_, Candidate::One(index)) => Some(index),
        _ => None,
    }
}

impl<'a> ListBuilder<'a> {
    pub fn new(style: ListStyle) -> Self {
        Self {
            style,
            left_bracket: None,
            elements: Vec::new(),
            right_bracket: None,
            must_split: false,
            leading_comments: Vec::new(),
            comments_before_comma: CommentSequence::EMPTY,
        }
    }

    pub fn build(self, v: &mut Visitor<'a>, force_split: bool, block_shaped: bool) -> PieceId {
        if self.elements.is_empty() {
            return v.build(|v| {
                for bracket in [self.left_bracket, self.right_bracket]
                    .into_iter()
                    .flatten()
                {
                    v.add(bracket);
                }
            });
        }
        let last_non_comment = self
            .elements
            .iter()
            .rposition(|element| element.content.is_some());
        let has_block_element = self
            .elements
            .iter()
            .any(|element| element.allow_newlines_when_unsplit);
        let mut elements = Vec::with_capacity(self.elements.len());
        for (index, element) in self.elements.into_iter().enumerate() {
            let leading_comments = v.pieces.slice(&element.leading_comments);
            let hanging_comments = v.pieces.slice(&element.hanging_comments);
            let piece = v.pieces.add(Kind::ListElement(Box::new(ListElement {
                leading_comments,
                content: element.content,
                hanging_comments,
                comments_before_delimiter: element.comments_before_delimiter,
                delimiter: element.delimiter,
                allow_newlines_when_unsplit: element.allow_newlines_when_unsplit,
                indent_when_block_formatted: element.indent_when_block_formatted,
                blank_after: element.blank_after,
            })));
            let has_element_after = last_non_comment.is_some_and(|last| index < last);
            let comma = match self.style.commas {
                Commas::AlwaysTrailing => Some(LIST_ELEMENT_COMMA),
                Commas::Trailing if !has_element_after => None,
                Commas::Trailing => Some(LIST_ELEMENT_COMMA),
                Commas::NonTrailing if has_element_after => Some(LIST_ELEMENT_COMMA),
                Commas::NonTrailing | Commas::None => Some(UNSPLIT),
            };
            if let Some(state) = comma {
                v.pieces.pin(piece, state);
            }
            elements.push(piece);
        }
        let elements = v.pieces.slice(&elements);
        let piece = v.pieces.add(Kind::List(Box::new(List {
            before: self.left_bracket,
            elements,
            after: self.right_bracket,
            style: self.style,
            last_non_comment,
            block_shaped,
            has_block_element,
        })));
        if self.must_split || force_split {
            v.pieces.pin(piece, SPLIT);
        }
        piece
    }

    pub fn left_bracket(&mut self, v: &mut Visitor<'a>, bracket: TokenId) {
        self.left_bracket = Some(v.token_piece(bracket));
    }

    pub fn add_left_bracket(&mut self, piece: PieceId) {
        self.left_bracket = Some(piece);
    }

    pub fn right_bracket(&mut self, v: &mut Visitor<'a>, bracket: TokenId) {
        self.finish(v, bracket, None, None);
    }

    pub fn right_bracket_after_delimiter(
        &mut self,
        v: &mut Visitor<'a>,
        bracket: TokenId,
        delimiter: Option<TokenId>,
    ) {
        self.finish(v, bracket, delimiter, None);
    }

    pub fn right_bracket_after_semicolon(
        &mut self,
        v: &mut Visitor<'a>,
        bracket: TokenId,
        semicolon: Option<TokenId>,
    ) {
        self.finish(v, bracket, None, semicolon);
    }

    fn finish(
        &mut self,
        v: &mut Visitor<'a>,
        bracket: TokenId,
        delimiter: Option<TokenId>,
        semicolon: Option<TokenId>,
    ) {
        let mut comments = v.comments.take_before(bracket);
        for token in [delimiter, semicolon].into_iter().flatten() {
            comments = v.comments.take_before(token).concatenate(comments);
        }
        self.add_comments(v, comments, false);
        self.right_bracket = Some(v.build(|v| {
            v.token(delimiter);
            v.token(bracket);
        }));
    }

    pub fn add(&mut self, piece: PieceId) {
        self.elements.push(Element {
            leading_comments: std::mem::take(&mut self.leading_comments),
            content: Some(piece),
            ..Element::default()
        });
        self.comments_before_comma = CommentSequence::EMPTY;
    }

    pub fn add_inner_builder(&mut self, v: &mut Visitor<'a>, inner: Self, force_split: bool) {
        let comments = inner.comments_before_comma.clone();
        let piece = inner.build(v, force_split, true);
        self.add(piece);
        self.comments_before_comma = comments;
    }

    pub fn add_comments_before(&mut self, v: &mut Visitor<'a>, token: TokenId) {
        let comments = v.comments.take_before(token);
        self.add_comments(v, comments, true);
    }

    pub fn visit(&mut self, v: &mut Visitor<'a>, element: NodeId) {
        self.add_comments_before(v, v.ast.begin(element));
        let piece = v.node_piece(element);
        self.add(piece);
        let next = v.ast.next(v.ast.end(element));
        if v.ast.kind(next) == TokenKind::Comma {
            self.comments_before_comma = v.comments.take_before(next);
        }
    }

    pub fn visit_all(&mut self, v: &mut Visitor<'a>, elements: &[NodeId]) {
        for &element in elements {
            self.visit(v, element);
        }
    }

    pub fn left_delimiter(&mut self, v: &mut Visitor<'a>, delimiter: TokenId) {
        let before = std::mem::replace(&mut self.comments_before_comma, CommentSequence::EMPTY);
        self.comments_before_comma = before.concatenate(v.comments.take_before(delimiter));
        if let Some(last) = self.elements.last_mut() {
            last.delimiter = v.ast.kind(delimiter).text().unwrap_or("");
        }
    }

    fn mark_blank_after_last(&mut self) {
        if let Some(last) = self.elements.last_mut() {
            last.blank_after = true;
        }
    }

    fn add_comments(
        &mut self,
        v: &mut Visitor<'a>,
        comments: CommentSequence<'a>,
        has_element_after: bool,
    ) {
        let blank_at_end = comments.lines_before_next_token() > 1;
        if self.comments_before_comma.is_empty() && comments.is_empty() && !blank_at_end {
            return;
        }
        if self.comments_before_comma.requires_newline() || comments.requires_newline() {
            self.must_split = true;
        }
        let split = self.split_comments(comments, has_element_after);
        let mut hang = |comment: &SourceComment<'a>, before_delimiter: bool| {
            let piece = v.comment_piece(comment);
            if let Some(last) = self.elements.last_mut() {
                last.hanging_comments.push(piece);
                last.comments_before_delimiter += usize::from(before_delimiter);
            }
        };
        for comment in split.inline.comments() {
            hang(comment, true);
        }
        for comment in split.hanging.comments() {
            hang(comment, false);
        }
        let mut wrote_blank = false;
        if !has_element_after && !self.elements.is_empty() && blank_at_end {
            self.mark_blank_after_last();
            wrote_blank = true;
        }
        for (index, comment) in split.separate.comments().iter().enumerate() {
            if split.separate.lines_before(index) > 1 && !self.elements.is_empty() {
                self.mark_blank_after_last();
                wrote_blank = true;
            }
            let piece = v.comment_piece(comment);
            self.elements.push(Element {
                hanging_comments: vec![piece],
                ..Element::default()
            });
        }
        if !wrote_blank && blank_at_end {
            self.mark_blank_after_last();
        }
        for comment in split.leading.comments() {
            let piece = v.comment_piece(comment);
            self.leading_comments.push(piece);
        }
    }

    fn split_comments(
        &mut self,
        mut before_element: CommentSequence<'a>,
        has_element_after: bool,
    ) -> SplitComments<'a> {
        let mut before_comma =
            std::mem::replace(&mut self.comments_before_comma, CommentSequence::EMPTY);
        if !has_element_after {
            before_comma = before_comma.concatenate(before_element);
            before_element = CommentSequence::EMPTY;
        }
        let starts_with_line_comment = before_element
            .comments()
            .first()
            .is_some_and(|comment| comment.kind == CommentType::Line);
        if starts_with_line_comment && before_element.lines_before(0) == 0 {
            let (hanging, remaining) = before_element.split_at(1);
            before_comma = before_comma.concatenate(hanging);
            before_element = remaining;
        }
        self.comments_before_comma = before_comma.clone();
        let count_hanging = |comments: &CommentSequence<'a>, inline_only: bool| {
            if self.elements.is_empty() {
                return 0;
            }
            (0..comments.len())
                .take_while(|&index| {
                    comments.is_hanging(index)
                        && (!inline_only
                            || comments.comments()[index].kind == CommentType::InlineBlock)
                })
                .count()
        };
        let inline_count = count_hanging(&before_comma, true);
        let (inline, remaining) = before_comma.split_at(inline_count);
        let hanging_count = count_hanging(&remaining, false);
        let (hanging, separate_before_comma) = remaining.split_at(hanging_count);
        let leading_count = if has_element_after {
            (0..before_element.len())
                .rev()
                .take_while(|&index| before_element.is_leading(index))
                .count()
        } else {
            0
        };
        let leading_start = before_element.len() - leading_count;
        let (separate_after_comma, leading) = before_element.split_at(leading_start);
        SplitComments {
            inline,
            hanging,
            separate: separate_before_comma.concatenate(separate_after_comma),
            leading,
        }
    }

    pub fn set_block_argument(&mut self, ast: &Ast, arguments: &[NodeId]) {
        let Some(candidate) = candidate_block_argument(ast, arguments) else {
            return;
        };
        let is_named = |index: usize| matches!(ast.node(arguments[index]), Node::NamedArgument(_));
        if is_named(candidate) || candidate + 2 < arguments.len() {
            return;
        }
        if candidate == 1
            && ast.argument_block_format(arguments[1]) == BlockFormat::Function
            && !is_named(0)
        {
            let first = ast.argument_block_format(arguments[0]);
            if matches!(
                first,
                BlockFormat::UnindentedAdjacentStrings | BlockFormat::IndentedAdjacentStrings
            ) && let [strings, function, ..] = &mut self.elements[..]
            {
                strings.allow_newlines_when_unsplit = true;
                strings.indent_when_block_formatted =
                    first == BlockFormat::UnindentedAdjacentStrings;
                function.allow_newlines_when_unsplit = true;
                return;
            }
        }
        if let Some(element) = self.elements.get_mut(candidate) {
            element.allow_newlines_when_unsplit = true;
        }
    }
}
