use std::ops::Range;

use crate::syntax::{Raw, RawToken, SyntaxKind, TokenKind, Trivia, TriviaPiece};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Code,
    Comment,
    Operator(TokenKind),
    String,
    Segment,
}

#[derive(Clone, Copy, Debug)]
pub struct CodeToken<'a> {
    pub text: &'a str,
    pub kind: Kind,
    pub starts_item: bool,
    pub start: usize,
    pub end: usize,
}

impl PartialEq for CodeToken<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.text == other.text && self.kind == other.kind && self.starts_item == other.starts_item
    }
}

impl Eq for CodeToken<'_> {}

impl std::fmt::Display for CodeToken<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.text)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strings {
    Joined,
    AsTokens,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unordered {
    Nothing,
    Imports,
    Modifiers,
    Accessors,
}

#[derive(Clone, Copy, Debug)]
pub struct Reading {
    pub strings: Strings,
    pub unordered: Unordered,
}

#[derive(Debug, Default)]
pub struct CodeContent<'a> {
    pub tokens: Vec<CodeToken<'a>>,
    pub string_text: String,
}

impl<'a> CodeContent<'a> {
    pub fn new(root: Raw<'a>, reading: Reading) -> Self {
        let mut walker = Walker {
            reading,
            content: Self::default(),
            position: 0,
            starts_item: false,
            is_in_string: false,
        };
        walker.visit(root, None);
        walker.content
    }
}

struct Walker<'a> {
    reading: Reading,
    content: CodeContent<'a>,
    position: usize,
    starts_item: bool,
    is_in_string: bool,
}

impl<'a> Walker<'a> {
    fn visit(&mut self, node: Raw<'a>, optional_comma: Option<Raw<'a>>) {
        if let Some(token) = node.token() {
            self.visit_token(token, optional_comma.is_some_and(|c| std::ptr::eq(c, node)));
            return;
        }
        self.starts_item |= matches!(
            node.kind,
            SyntaxKind::CodeBlockItem | SyntaxKind::MemberBlockItem
        );
        let was_in_string = self.is_in_string;
        self.is_in_string = node.kind == SyntaxKind::StringSegment;
        let is_joined = self.reading.strings == Strings::Joined;
        let optional_comma = if is_joined && may_change_trailing_comma(node.kind) {
            last_child(node).and_then(last_child)
        } else {
            optional_comma
        };
        if is_unordered(self.reading.unordered, node.kind) {
            self.visit_unordered(node, optional_comma);
        } else {
            for child in node.children().iter().flatten() {
                self.visit(child, optional_comma);
            }
        }
        if node.kind == SyntaxKind::CompositionTypeElement
            && let Some(ampersand) = self
                .content
                .tokens
                .iter_mut()
                .rev()
                .find(|token| token.kind != Kind::Comment)
                .filter(|token| token.text == "&")
        {
            ampersand.kind = Kind::Code;
        }
        self.is_in_string = was_in_string;
    }

    fn visit_unordered(&mut self, node: Raw<'a>, optional_comma: Option<Raw<'a>>) {
        let sorts_every_child = self.reading.unordered != Unordered::Imports;
        let mut groups: Vec<Range<usize>> = Vec::new();
        for child in node.children().iter().flatten() {
            let start = self.content.tokens.len();
            self.visit(child, optional_comma);
            if sorts_every_child || is_import(child) {
                groups.push(start..self.content.tokens.len());
            } else {
                self.sort_groups(&groups);
                groups.clear();
            }
        }
        self.sort_groups(&groups);
    }

    fn sort_groups(&mut self, groups: &[Range<usize>]) {
        let (Some(first), Some(last)) = (groups.first(), groups.last()) else {
            return;
        };
        let range = first.start..last.end;
        let tokens = &self.content.tokens;
        let mut sorted: Vec<&[CodeToken<'a>]> = groups
            .iter()
            .filter_map(|group| tokens.get(group.clone()))
            .collect();
        sorted.sort_by_cached_key(|group| {
            let texts: Vec<&str> = group
                .iter()
                .filter(|token| token.kind != Kind::Comment)
                .map(|token| token.text)
                .collect();
            texts.join(" ")
        });
        let sorted: Vec<CodeToken<'a>> = sorted.concat();
        let keeps_flags_in_place = self.reading.unordered != Unordered::Imports;
        if let Some(slots) = self.content.tokens.get_mut(range)
            && slots.len() == sorted.len()
        {
            let is_code = |token: &&CodeToken<'a>| token.kind != Kind::Comment;
            let flags: Vec<bool> = slots
                .iter()
                .filter(is_code)
                .map(|slot| slot.starts_item)
                .collect();
            let mut flags = flags.into_iter();
            for (slot, token) in slots.iter_mut().zip(sorted) {
                let starts_item = if keeps_flags_in_place {
                    token.kind != Kind::Comment && flags.next().unwrap_or_default()
                } else {
                    token.starts_item
                };
                *slot = CodeToken {
                    starts_item,
                    ..token
                };
            }
        }
    }

    fn visit_token(&mut self, token: &RawToken<'a>, is_optional_comma: bool) {
        if !token.present {
            return;
        }
        self.visit_trivia(token.leading);
        let start = self.position;
        self.position += token.text.len();
        let skips = token.text.is_empty() || (is_optional_comma && token.kind == TokenKind::Comma);
        if !skips {
            self.push_token(token, start);
        }
        self.visit_trivia(token.trailing);
    }

    fn push_token(&mut self, token: &RawToken<'a>, start: usize) {
        if self.is_in_string && self.reading.strings == Strings::Joined {
            self.visit_string_segment(token.text);
            return;
        }
        let kind = if self.is_in_string {
            Kind::String
        } else if has_meaningful_spacing(token.kind) {
            Kind::Operator(token.kind)
        } else {
            Kind::Code
        };
        self.content.tokens.push(CodeToken {
            text: token.text,
            kind,
            starts_item: std::mem::take(&mut self.starts_item),
            start,
            end: self.position,
        });
    }

    fn visit_string_segment(&mut self, text: &str) {
        self.content.string_text.push_str(text);
        let is_open = self
            .content
            .tokens
            .last()
            .is_some_and(|token| token.kind == Kind::Segment);
        if !is_open {
            self.content.tokens.push(CodeToken {
                text: "",
                kind: Kind::Segment,
                starts_item: false,
                start: self.position,
                end: self.position,
            });
        }
    }

    fn visit_trivia(&mut self, trivia: Trivia<'a>) {
        for piece in trivia {
            let start = self.position;
            self.position += piece.byte_len();
            if let TriviaPiece::BlockComment(text)
            | TriviaPiece::DocBlockComment(text)
            | TriviaPiece::DocLineComment(text)
            | TriviaPiece::LineComment(text)
            | TriviaPiece::UnexpectedText(text) = piece
            {
                let lines = text
                    .split(['\n', '\r'])
                    .map(str::trim)
                    .filter(|line| !line.is_empty());
                self.content.tokens.extend(lines.map(|line| CodeToken {
                    text: line,
                    kind: Kind::Comment,
                    starts_item: false,
                    start,
                    end: self.position,
                }));
            }
        }
    }
}

fn last_child(node: Raw<'_>) -> Option<Raw<'_>> {
    node.children().iter().rev().flatten().next().copied()
}

fn is_unordered(unordered: Unordered, kind: SyntaxKind) -> bool {
    match unordered {
        Unordered::Nothing => false,
        Unordered::Imports => kind == SyntaxKind::CodeBlockItemList,
        Unordered::Modifiers => kind == SyntaxKind::DeclModifierList,
        Unordered::Accessors => kind == SyntaxKind::AccessorDeclList,
    }
}

fn is_import(item: Raw<'_>) -> bool {
    item.children()
        .iter()
        .flatten()
        .next()
        .is_some_and(|child| child.kind == SyntaxKind::ImportDecl)
}

const fn may_change_trailing_comma(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::ArrayElementList
            | SyntaxKind::DictionaryElementList
            | SyntaxKind::LabeledExprList
            | SyntaxKind::ClosureCaptureList
            | SyntaxKind::EnumCaseParameterList
            | SyntaxKind::FunctionParameterList
            | SyntaxKind::GenericParameterList
            | SyntaxKind::TuplePatternElementList
    )
}

const fn has_meaningful_spacing(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::BinaryOperator
            | TokenKind::PrefixOperator
            | TokenKind::PostfixOperator
            | TokenKind::InfixQuestionMark
            | TokenKind::PostfixQuestionMark
            | TokenKind::ExclamationMark
            | TokenKind::PrefixAmpersand
    )
}
