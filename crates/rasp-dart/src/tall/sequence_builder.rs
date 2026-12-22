use crate::ast::NodeId;
use crate::token::TokenId;

use super::piece::{Kind, PieceId, SequenceElement};
use super::state::Indent;
use super::writer::Visitor;

struct Element {
    indent: Indent,
    piece: PieceId,
    hanging_comments: Vec<PieceId>,
    blank_after: bool,
}

#[derive(Default)]
pub(super) struct SequenceBuilder {
    left_bracket: Option<PieceId>,
    elements: Vec<Element>,
    right_bracket: Option<PieceId>,
    allow_blank: bool,
}

impl SequenceBuilder {
    pub fn build(mut self, v: &mut Visitor<'_>, force_split: bool) -> PieceId {
        let has_brackets = self.left_bracket.is_some() || self.right_bracket.is_some();
        match &self.elements[..] {
            [] => {
                return v.build(|v| {
                    if let Some(bracket) = self.left_bracket {
                        v.add(bracket);
                    }
                    if force_split || self.left_bracket.is_none() {
                        v.add_piece(Kind::Newline);
                    }
                    if let Some(bracket) = self.right_bracket {
                        v.add(bracket);
                    }
                });
            }
            [only] if !has_brackets && only.hanging_comments.is_empty() => return only.piece,
            _ => {}
        }
        if let Some(last) = self.elements.last_mut() {
            last.blank_after = false;
        }
        let mut elements = Vec::with_capacity(self.elements.len());
        for element in self.elements {
            let hanging_comments = v.pieces.slice(&element.hanging_comments);
            elements.push(v.pieces.add(Kind::SequenceElement(SequenceElement {
                indent: element.indent,
                piece: element.piece,
                hanging_comments,
                blank_after: element.blank_after,
            })));
        }
        let elements = v.pieces.slice(&elements);
        let sequence = v.pieces.add(Kind::Sequence(elements));
        match (self.left_bracket, self.right_bracket) {
            (Some(left_bracket), Some(right_bracket)) => v.pieces.add(Kind::Block {
                left_bracket,
                elements: sequence,
                right_bracket,
            }),
            _ => sequence,
        }
    }

    pub fn left_bracket(&mut self, v: &mut Visitor<'_>, bracket: TokenId) {
        self.left_bracket = Some(v.token_piece(bracket));
    }

    pub fn soft_left_bracket(&mut self, v: &mut Visitor<'_>, bracket: TokenId) {
        self.left_bracket = Some(v.soft_token_piece(bracket));
    }

    pub fn right_bracket(&mut self, v: &mut Visitor<'_>, bracket: TokenId) {
        self.add_comments_before(v, bracket);
        self.right_bracket = Some(v.token_piece(bracket));
    }

    pub fn add(&mut self, piece: PieceId) {
        self.add_indented(piece, Indent::None);
    }

    fn add_indented(&mut self, piece: PieceId, indent: Indent) {
        self.elements.push(Element {
            indent,
            piece,
            hanging_comments: Vec::new(),
            blank_after: false,
        });
        self.allow_blank = true;
    }

    pub fn add_without_blank_after(&mut self, piece: PieceId) {
        self.add(piece);
        self.allow_blank = false;
    }

    pub fn visit(&mut self, v: &mut Visitor<'_>, node: NodeId) {
        self.visit_element(v, node, Indent::None, false);
    }

    pub fn visit_spaced(&mut self, v: &mut Visitor<'_>, node: NodeId, blank_before: bool) {
        self.visit_element(v, node, Indent::None, blank_before);
    }

    pub fn visit_indented(&mut self, v: &mut Visitor<'_>, node: NodeId) {
        self.visit_element(v, node, Indent::Block, false);
    }

    fn visit_element(
        &mut self,
        v: &mut Visitor<'_>,
        node: NodeId,
        indent: Indent,
        blank_before: bool,
    ) {
        let token = v.ast.begin(node);
        let wrote_blank = self.add_all_comments_before(v, token, indent, blank_before);
        if blank_before && !wrote_blank {
            self.add_blank();
        }
        let piece = v.node_piece(node);
        self.add_indented(piece, indent);
    }

    pub fn add_blank(&mut self) {
        if self.allow_blank
            && let Some(last) = self.elements.last_mut()
        {
            last.blank_after = true;
        }
    }

    pub fn add_comments_before(&mut self, v: &mut Visitor<'_>, token: TokenId) {
        self.add_all_comments_before(v, token, Indent::None, false);
    }

    fn add_all_comments_before(
        &mut self,
        v: &mut Visitor<'_>,
        token: TokenId,
        indent: Indent,
        blank_before: bool,
    ) -> bool {
        let mut wrote_blank = false;
        let comments = v.comments.take_before(token);
        if blank_before && !comments.contains_blank_line() {
            self.add_blank();
            wrote_blank = true;
        }
        for (index, comment) in comments.comments().iter().enumerate() {
            let piece = v.comment_piece(comment);
            match self.elements.last_mut() {
                Some(last) if comments.is_hanging(index) => last.hanging_comments.push(piece),
                _ => {
                    if comments.lines_before(index) > 1 {
                        self.allow_blank = true;
                        self.add_blank();
                        wrote_blank = true;
                    }
                    self.elements.push(Element {
                        indent,
                        piece,
                        hanging_comments: Vec::new(),
                        blank_after: false,
                    });
                }
            }
        }
        if comments.lines_before_next_token() > 1 {
            if !comments.is_empty() {
                self.allow_blank = true;
            }
            self.add_blank();
            wrote_blank = true;
        }
        wrote_blank
    }
}
