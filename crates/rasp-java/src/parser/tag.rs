use super::Tok;
use crate::ast::BinaryOp;
use crate::token::{Keyword, Token, TokenKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tag {
    Identifier,
    Key(Keyword),
    Int,
    Long,
    Float,
    Double,
    Char,
    String,
    Text,
    True,
    False,
    Null,
    Underscore,
    LeftParen,
    RightParen,
    LeftBrace,
    RightBrace,
    LeftBracket,
    RightBracket,
    Semicolon,
    Comma,
    Dot,
    Ellipsis,
    At,
    DoubleColon,
    Arrow,
    Assign,
    Question,
    Colon,
    Not,
    Complement,
    Increment,
    Decrement,
    Binary(BinaryOp),
    Compound(BinaryOp),
    Eof,
}

impl Tag {
    pub(super) const LESS: Self = Self::Binary(BinaryOp::Less);
    pub(super) const GREATER: Self = Self::Binary(BinaryOp::Greater);
    pub(super) const SHIFT_RIGHT: Self = Self::Binary(BinaryOp::ShiftRight);
    pub(super) const UNSIGNED_SHIFT_RIGHT: Self = Self::Binary(BinaryOp::UnsignedShiftRight);
    pub(super) const AND: Self = Self::Binary(BinaryOp::BitAnd);
    pub(super) const OR: Self = Self::Binary(BinaryOp::BitOr);

    pub(super) const fn describe(self) -> &'static str {
        match self {
            Self::Identifier => "a name",
            Self::LeftParen => "'('",
            Self::RightParen => "')'",
            Self::LeftBrace => "'{'",
            Self::RightBrace => "'}'",
            Self::LeftBracket => "'['",
            Self::RightBracket => "']'",
            Self::Semicolon => "';'",
            Self::Comma => "','",
            Self::Dot => "'.'",
            Self::DoubleColon => "'::'",
            Self::Arrow => "'->'",
            Self::Assign => "'='",
            Self::Colon => "':'",
            Self::Key(Keyword::Class) => "'class'",
            Self::Key(Keyword::While) => "'while'",
            Self::Key(Keyword::Import) => "'import'",
            Self::Binary(BinaryOp::Greater) => "'>'",
            Self::Binary(BinaryOp::Less) => "'<'",
            Self::Eof => "the end of the file",
            _ => "another token",
        }
    }

    pub(super) const fn is_primitive(self) -> bool {
        matches!(
            self,
            Self::Key(
                Keyword::Boolean
                    | Keyword::Byte
                    | Keyword::Char
                    | Keyword::Double
                    | Keyword::Float
                    | Keyword::Int
                    | Keyword::Long
                    | Keyword::Short
            )
        )
    }

    pub(super) const fn is_primitive_or_void(self) -> bool {
        self.is_primitive() || matches!(self, Self::Key(Keyword::Void))
    }

    pub(super) const fn is_name(self) -> bool {
        matches!(self, Self::Identifier | Self::Underscore)
    }

    pub(super) const fn is_literal(self) -> bool {
        matches!(
            self,
            Self::Int
                | Self::Long
                | Self::Float
                | Self::Double
                | Self::Char
                | Self::String
                | Self::Text
                | Self::True
                | Self::False
                | Self::Null
        )
    }

    pub(super) const fn closing_angles(self) -> usize {
        match self {
            Self::GREATER => 1,
            Self::SHIFT_RIGHT => 2,
            Self::UNSIGNED_SHIFT_RIGHT => 3,
            _ => 0,
        }
    }
}

fn operator(text: &[u8]) -> Tag {
    let op = match text {
        b"?" => return Tag::Question,
        b":" => return Tag::Colon,
        b"!" => return Tag::Not,
        b"~" => return Tag::Complement,
        b"++" => return Tag::Increment,
        b"--" => return Tag::Decrement,
        b"==" => return Tag::Binary(BinaryOp::Equal),
        b"!=" => return Tag::Binary(BinaryOp::NotEqual),
        b"<=" => return Tag::Binary(BinaryOp::LessEqual),
        b">=" => return Tag::Binary(BinaryOp::GreaterEqual),
        b"<" => return Tag::LESS,
        b">" => return Tag::GREATER,
        b"||" => return Tag::Binary(BinaryOp::Or),
        b"&&" => return Tag::Binary(BinaryOp::And),
        [b'|', ..] => BinaryOp::BitOr,
        [b'^', ..] => BinaryOp::BitXor,
        [b'&', ..] => BinaryOp::BitAnd,
        [b'<', b'<', ..] => BinaryOp::ShiftLeft,
        [b'>', b'>', b'>', ..] => BinaryOp::UnsignedShiftRight,
        [b'>', b'>', ..] => BinaryOp::ShiftRight,
        [b'+', ..] => BinaryOp::Plus,
        [b'-', ..] => BinaryOp::Minus,
        [b'*', ..] => BinaryOp::Multiply,
        [b'/', ..] => BinaryOp::Divide,
        _ => BinaryOp::Remainder,
    };
    if text.ends_with(b"=") {
        Tag::Compound(op)
    } else {
        Tag::Binary(op)
    }
}

const fn tag(kind: TokenKind) -> Tag {
    match kind {
        TokenKind::Identifier | TokenKind::Operator => Tag::Identifier,
        TokenKind::Keyword(keyword) => Tag::Key(keyword),
        TokenKind::IntLiteral => Tag::Int,
        TokenKind::LongLiteral => Tag::Long,
        TokenKind::FloatLiteral => Tag::Float,
        TokenKind::DoubleLiteral => Tag::Double,
        TokenKind::CharLiteral => Tag::Char,
        TokenKind::StringLiteral => Tag::String,
        TokenKind::TextBlock => Tag::Text,
        TokenKind::True => Tag::True,
        TokenKind::False => Tag::False,
        TokenKind::Null => Tag::Null,
        TokenKind::Underscore => Tag::Underscore,
        TokenKind::LeftParen => Tag::LeftParen,
        TokenKind::RightParen => Tag::RightParen,
        TokenKind::LeftBrace => Tag::LeftBrace,
        TokenKind::RightBrace => Tag::RightBrace,
        TokenKind::LeftBracket => Tag::LeftBracket,
        TokenKind::RightBracket => Tag::RightBracket,
        TokenKind::Semicolon => Tag::Semicolon,
        TokenKind::Comma => Tag::Comma,
        TokenKind::Dot => Tag::Dot,
        TokenKind::Ellipsis => Tag::Ellipsis,
        TokenKind::At => Tag::At,
        TokenKind::DoubleColon => Tag::DoubleColon,
        TokenKind::Arrow => Tag::Arrow,
        TokenKind::Assign => Tag::Assign,
        TokenKind::Eof => Tag::Eof,
    }
}

pub(super) fn classify(source: &str, tokens: &[Token]) -> Vec<Tok> {
    let bytes = source.as_bytes();
    let mut toks: Vec<Tok> = Vec::with_capacity(tokens.len());
    let mut open = Vec::new();
    for token in tokens {
        let tag = if token.kind == TokenKind::Operator {
            let range = token.start as usize..token.end as usize;
            operator(bytes.get(range).unwrap_or(&[]))
        } else {
            tag(token.kind)
        };
        let index = toks.len();
        if tag == Tag::LeftParen {
            open.push(index);
        } else if tag == Tag::RightParen
            && let Some(opened) = open.pop().and_then(|at| toks.get_mut(at))
        {
            opened.close = u32::try_from(index).unwrap_or(0);
        }
        toks.push(Tok {
            start: token.start,
            end: token.end,
            close: 0,
            tag,
        });
    }
    toks
}
