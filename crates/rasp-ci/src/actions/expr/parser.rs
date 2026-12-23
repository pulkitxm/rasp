use super::ExprError;
use super::lexer::{Lexer, Token, TokenKind};
use crate::actions::go::{self, quote, quotes};

const MAX_DEPTH: usize = 100;
const MAX_HEIGHT: usize = 500;
pub(crate) const TOO_DEEP: &str = "expression is nested too deeply";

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
        first: Box<Self>,
        rest: Vec<Self>,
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
            Self::Compare { left, .. } => left.token(),
            Self::Logical { first, .. } => first.token(),
        }
    }
}

struct Tree<'a> {
    expr: Expr<'a>,
    height: usize,
}

impl<'a> Tree<'a> {
    const fn leaf(expr: Expr<'a>) -> Self {
        Self { expr, height: 1 }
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
        return Ok(root.expr);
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

    fn identifier(&mut self) -> Option<Tree<'a>> {
        let token = self.advance();
        if self.current.kind != TokenKind::LeftParen {
            return Some(Tree::leaf(match token.value {
                "null" => Expr::Null(token),
                "true" | "false" => Expr::Bool(token),
                name => Expr::Variable {
                    name: name.to_lowercase(),
                    token,
                },
            }));
        }
        _ = self.advance();
        let mut args = Vec::new();
        let mut height = 0;
        if self.current.kind == TokenKind::RightParen {
            _ = self.advance();
        } else {
            loop {
                let arg = self.logical_or()?;
                height = height.max(arg.height);
                args.push(arg.expr);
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
        self.grown(
            Expr::Call {
                callee: token.value,
                args,
                token,
            },
            height,
        )
    }

    fn nested(&mut self) -> Option<Tree<'a>> {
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

    fn number(&mut self) -> Option<Tree<'a>> {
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
        Some(Tree::leaf(Expr::Number(self.advance())))
    }

    fn primary(&mut self) -> Option<Tree<'a>> {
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
                Some(Tree::leaf(Expr::String {
                    value: inner.replace("''", "'"),
                    token,
                }))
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

    fn grown(&mut self, expr: Expr<'a>, below: usize) -> Option<Tree<'a>> {
        if below >= MAX_HEIGHT {
            self.fail(TOO_DEEP.to_owned());
            return None;
        }
        Some(Tree {
            expr,
            height: below + 1,
        })
    }

    fn postfix(&mut self) -> Option<Tree<'a>> {
        let mut tree = self.primary()?;
        loop {
            match self.current.kind {
                TokenKind::Dot => {
                    _ = self.advance();
                    let receiver = Box::new(tree.expr);
                    let access = match self.current.kind {
                        TokenKind::Star => {
                            _ = self.advance();
                            Expr::Filter { receiver }
                        }
                        TokenKind::Ident => Expr::Property {
                            receiver,
                            property: self.advance().value.to_lowercase(),
                        },
                        _ => {
                            self.unexpected(
                                "object property dereference like 'a.b' or array element dereference like 'a.*'",
                                &[TokenKind::Ident, TokenKind::Star],
                            );
                            return None;
                        }
                    };
                    tree = self.grown(access, tree.height)?;
                }
                TokenKind::LeftBracket => {
                    _ = self.advance();
                    let index = self.logical_or()?;
                    let height = tree.height.max(index.height);
                    let access = Expr::Index {
                        operand: Box::new(tree.expr),
                        index: Box::new(index.expr),
                    };
                    tree = self.grown(access, height)?;
                    if self.current.kind != TokenKind::RightBracket {
                        self.unexpected(
                            "closing bracket ']' for index access",
                            &[TokenKind::RightBracket],
                        );
                        return None;
                    }
                    _ = self.advance();
                }
                _ => return Some(tree),
            }
        }
    }

    fn prefix(&mut self) -> Option<Tree<'a>> {
        if self.current.kind != TokenKind::Not {
            return self.postfix();
        }
        let token = self.advance();
        let operand = self.nest(Self::prefix)?;
        let not = Expr::Not {
            operand: Box::new(operand.expr),
            token,
        };
        self.grown(not, operand.height)
    }

    fn nest(&mut self, parse: impl FnOnce(&mut Self) -> Option<Tree<'a>>) -> Option<Tree<'a>> {
        if self.depth >= MAX_DEPTH {
            self.fail(TOO_DEEP.to_owned());
            return None;
        }
        self.depth += 1;
        let parsed = parse(self);
        self.depth -= 1;
        parsed
    }

    fn compare(&mut self) -> Option<Tree<'a>> {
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
        let height = left.height.max(right.height);
        let compared = Expr::Compare {
            op,
            left: Box::new(left.expr),
            right: Box::new(right.expr),
        };
        self.grown(compared, height)
    }

    fn logical(
        &mut self,
        op: LogicalOp,
        operator: TokenKind,
        term: impl Fn(&mut Self) -> Option<Tree<'a>>,
    ) -> Option<Tree<'a>> {
        let first = term(self)?;
        if self.current.kind != operator {
            return Some(first);
        }
        let mut height = first.height;
        let mut rest = Vec::new();
        while self.current.kind == operator {
            _ = self.advance();
            let next = term(self)?;
            height = height.max(next.height);
            rest.push(next.expr);
        }
        let joined = Expr::Logical {
            op,
            first: Box::new(first.expr),
            rest,
        };
        self.grown(joined, height)
    }

    fn logical_and(&mut self) -> Option<Tree<'a>> {
        self.logical(LogicalOp::And, TokenKind::And, Self::compare)
    }

    fn logical_or(&mut self) -> Option<Tree<'a>> {
        self.nest(|parser| parser.logical(LogicalOp::Or, TokenKind::Or, Self::logical_and))
    }
}
