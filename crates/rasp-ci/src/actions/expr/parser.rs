use super::ExprError;
use super::lexer::{Lexer, Token, TokenKind};
use crate::actions::go::{self, quote, quotes};

const MAX_DEPTH: usize = 200;
const MAX_CHAIN: usize = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CompareOp {
    Less,
    LessEq,
    Greater,
    GreaterEq,
    Eq,
    NotEq,
}

impl CompareOp {
    pub(crate) const fn symbol(self) -> &'static str {
        match self {
            Self::Less => "<",
            Self::LessEq => "<=",
            Self::Greater => ">",
            Self::GreaterEq => ">=",
            Self::Eq => "==",
            Self::NotEq => "!=",
        }
    }

    pub(crate) const fn is_equality(self) -> bool {
        matches!(self, Self::Eq | Self::NotEq)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LogicalOp {
    And,
    Or,
}

#[derive(Debug)]
pub(crate) enum Expr<'a> {
    Variable {
        name: String,
        token: Token<'a>,
    },
    Null(Token<'a>),
    Bool(Token<'a>),
    Number(Token<'a>),
    String {
        value: String,
        token: Token<'a>,
    },
    Property {
        receiver: Box<Self>,
        property: String,
    },
    Filter {
        receiver: Box<Self>,
    },
    Index {
        operand: Box<Self>,
        index: Box<Self>,
    },
    Not {
        operand: Box<Self>,
        token: Token<'a>,
    },
    Compare {
        op: CompareOp,
        left: Box<Self>,
        right: Box<Self>,
    },
    Logical {
        op: LogicalOp,
        left: Box<Self>,
        right: Box<Self>,
    },
    Call {
        callee: &'a str,
        args: Vec<Self>,
        token: Token<'a>,
    },
}

impl<'a> Expr<'a> {
    pub(crate) fn token(&self) -> Token<'a> {
        match self {
            Self::Variable { token, .. }
            | Self::Null(token)
            | Self::Bool(token)
            | Self::Number(token)
            | Self::String { token, .. }
            | Self::Not { token, .. }
            | Self::Call { token, .. } => *token,
            Self::Property { receiver, .. } | Self::Filter { receiver } => receiver.token(),
            Self::Index { operand, .. } => operand.token(),
            Self::Compare { left, .. } | Self::Logical { left, .. } => left.token(),
        }
    }
}

struct Parser<'l, 'a> {
    lexer: &'l mut Lexer<'a>,
    current: Token<'a>,
    error: Option<ExprError>,
    depth: usize,
}

pub(crate) fn parse<'a>(lexer: &mut Lexer<'a>) -> Result<Expr<'a>, ExprError> {
    let current = lexer.next_token();
    let mut parser = Parser {
        lexer,
        current,
        error: None,
        depth: 0,
    };
    let root = parser.logical_or();
    if let Some(error) = parser.lexer.error.take().or_else(|| parser.error.take()) {
        return Err(error);
    }
    let Some(root) = root else {
        return Err(parser.failure("expression could not be parsed".to_owned()));
    };
    if parser.current.kind == TokenKind::End {
        return Ok(root);
    }
    let mut rest = vec![parser.current.kind.name()];
    loop {
        let token = parser.lexer.next_token();
        if token.kind == TokenKind::End {
            break;
        }
        rest.push(token.kind.name());
    }
    Err(parser.failure(format!(
        "parser did not reach end of input after parsing the expression. {} remaining token(s) in the input: {}",
        rest.len(),
        quotes(&rest)
    )))
}

impl<'a> Parser<'_, 'a> {
    const fn failure(&self, message: String) -> ExprError {
        ExprError {
            message,
            line: self.current.line,
            column: self.current.column,
        }
    }

    fn fail(&mut self, message: String) {
        if self.error.is_none() {
            self.error = Some(self.failure(message));
        }
    }

    fn unexpected(&mut self, place: &str, expected: &[TokenKind]) {
        let what = if self.current.kind == TokenKind::End {
            "end of input".to_owned()
        } else {
            format!("token {}", quote(self.current.kind.name()))
        };
        let expected = quotes(expected.iter().map(|kind| kind.name()));
        self.fail(format!(
            "unexpected {what} while parsing {place}. expecting {expected}"
        ));
    }

    fn advance(&mut self) -> Token<'a> {
        let next = self.lexer.next_token();
        std::mem::replace(&mut self.current, next)
    }

    fn identifier(&mut self) -> Option<Expr<'a>> {
        let token = self.advance();
        if self.current.kind != TokenKind::LeftParen {
            return Some(match token.value {
                "null" => Expr::Null(token),
                "true" | "false" => Expr::Bool(token),
                name => Expr::Variable {
                    name: name.to_lowercase(),
                    token,
                },
            });
        }
        _ = self.advance();
        let mut args = Vec::new();
        if self.current.kind == TokenKind::RightParen {
            _ = self.advance();
        } else {
            loop {
                args.push(self.logical_or()?);
                match self.current.kind {
                    TokenKind::Comma => _ = self.advance(),
                    TokenKind::RightParen => {
                        _ = self.advance();
                        break;
                    }
                    _ => {
                        self.unexpected(
                            "arguments of function call",
                            &[TokenKind::Comma, TokenKind::RightParen],
                        );
                        return None;
                    }
                }
            }
        }
        Some(Expr::Call {
            callee: token.value,
            args,
            token,
        })
    }

    fn nested(&mut self) -> Option<Expr<'a>> {
        _ = self.advance();
        let nested = self.logical_or()?;
        if self.current.kind != TokenKind::RightParen {
            self.unexpected(
                "closing ')' of nested expression (...)",
                &[TokenKind::RightParen],
            );
            return None;
        }
        _ = self.advance();
        Some(nested)
    }

    fn number(&mut self) -> Option<Expr<'a>> {
        let token = self.current;
        let fault = if token.kind == TokenKind::Int {
            go::parse_signed(token.value, 1 << 31)
                .err()
                .map(|f| ("integer", f.describe("ParseInt", token.value)))
        } else {
            go::parse_float(token.value)
                .err()
                .map(|f| ("float", f.describe("ParseFloat", token.value)))
        };
        if let Some((kind, reason)) = fault {
            self.fail(format!(
                "parsing invalid {kind} literal {}: {reason}",
                quote(token.value)
            ));
            return None;
        }
        Some(Expr::Number(self.advance()))
    }

    fn primary(&mut self) -> Option<Expr<'a>> {
        match self.current.kind {
            TokenKind::Ident => self.identifier(),
            TokenKind::LeftParen => self.nested(),
            TokenKind::Int | TokenKind::Float => self.number(),
            TokenKind::String => {
                let token = self.advance();
                let inner = token
                    .value
                    .strip_prefix('\'')
                    .and_then(|s| s.strip_suffix('\''))
                    .unwrap_or_default();
                Some(Expr::String {
                    value: inner.replace("''", "'"),
                    token,
                })
            }
            _ => {
                self.unexpected(
                    "variable access, function call, null, bool, int, float or string",
                    &[
                        TokenKind::Ident,
                        TokenKind::LeftParen,
                        TokenKind::Int,
                        TokenKind::Float,
                        TokenKind::String,
                    ],
                );
                None
            }
        }
    }

    fn postfix(&mut self) -> Option<Expr<'a>> {
        let mut expr = self.primary()?;
        for _ in 0..MAX_CHAIN {
            match self.current.kind {
                TokenKind::Dot => {
                    _ = self.advance();
                    match self.current.kind {
                        TokenKind::Star => {
                            _ = self.advance();
                            expr = Expr::Filter {
                                receiver: Box::new(expr),
                            };
                        }
                        TokenKind::Ident => {
                            expr = Expr::Property {
                                receiver: Box::new(expr),
                                property: self.advance().value.to_lowercase(),
                            };
                        }
                        _ => {
                            self.unexpected(
                                "object property dereference like 'a.b' or array element dereference like 'a.*'",
                                &[TokenKind::Ident, TokenKind::Star],
                            );
                            return None;
                        }
                    }
                }
                TokenKind::LeftBracket => {
                    _ = self.advance();
                    let index = self.logical_or()?;
                    expr = Expr::Index {
                        operand: Box::new(expr),
                        index: Box::new(index),
                    };
                    if self.current.kind != TokenKind::RightBracket {
                        self.unexpected(
                            "closing bracket ']' for index access",
                            &[TokenKind::RightBracket],
                        );
                        return None;
                    }
                    _ = self.advance();
                }
                _ => return Some(expr),
            }
        }
        self.fail("expression has too many chained accesses".to_owned());
        None
    }

    fn prefix(&mut self) -> Option<Expr<'a>> {
        if self.current.kind != TokenKind::Not {
            return self.postfix();
        }
        let token = self.advance();
        let operand = self.nest(Self::prefix)?;
        Some(Expr::Not {
            operand: Box::new(operand),
            token,
        })
    }

    fn nest(&mut self, parse: impl Fn(&mut Self) -> Option<Expr<'a>>) -> Option<Expr<'a>> {
        if self.depth >= MAX_DEPTH {
            self.fail("expression is nested too deeply".to_owned());
            return None;
        }
        self.depth += 1;
        let parsed = parse(self);
        self.depth -= 1;
        parsed
    }

    fn compare(&mut self) -> Option<Expr<'a>> {
        let left = self.prefix()?;
        let op = match self.current.kind {
            TokenKind::Less => CompareOp::Less,
            TokenKind::LessEq => CompareOp::LessEq,
            TokenKind::Greater => CompareOp::Greater,
            TokenKind::GreaterEq => CompareOp::GreaterEq,
            TokenKind::Eq => CompareOp::Eq,
            TokenKind::NotEq => CompareOp::NotEq,
            _ => return Some(left),
        };
        _ = self.advance();
        let right = self.nest(Self::compare)?;
        Some(Expr::Compare {
            op,
            left: Box::new(left),
            right: Box::new(right),
        })
    }

    fn logical_and(&mut self) -> Option<Expr<'a>> {
        let left = self.compare()?;
        if self.current.kind != TokenKind::And {
            return Some(left);
        }
        _ = self.advance();
        let right = self.nest(Self::logical_and)?;
        Some(Expr::Logical {
            op: LogicalOp::And,
            left: Box::new(left),
            right: Box::new(right),
        })
    }

    fn logical_or(&mut self) -> Option<Expr<'a>> {
        self.nest(|parser| {
            let left = parser.logical_and()?;
            if parser.current.kind != TokenKind::Or {
                return Some(left);
            }
            _ = parser.advance();
            let right = parser.logical_or()?;
            Some(Expr::Logical {
                op: LogicalOp::Or,
                left: Box::new(left),
                right: Box::new(right),
            })
        })
    }
}
