mod declarations;
mod expressions;
mod functions;
mod kinds;
mod literals;
mod lookahead;
mod members;
mod modifiers;
mod names;
mod patterns;
mod statements;
mod types;

use std::cell::Cell;

use kinds::{after_first_angle, is_word};

use crate::ast::{Ast, AstBuilder, Node, NodeId, NodeList, Scanned};
use crate::options::Features;
use crate::token::{Token, TokenId, TokenKind};
use crate::{Error, Options, Result};

const MOST_NESTING: u32 = 1200;
const MOST_HEIGHT: usize = 4000;
const TOO_DEEP: &str = "the code is nested too deeply";

#[derive(Clone, Copy, PartialEq, Eq)]
enum BodyKind {
    Sync,
    SyncStar,
    Async,
    AsyncStar,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LoopState {
    Outside,
    InSwitchCase,
    InLoop,
}

struct Checkpoint {
    cursor: TokenId,
    tokens: usize,
    changes: usize,
    nodes: usize,
    children: usize,
    token_children: usize,
    stack: usize,
    functions_allowed: bool,
    body_kind: BodyKind,
    loop_state: LoopState,
    depth: u32,
}

pub(super) struct Parser {
    scanned: Scanned,
    features: Features,
    ast: AstBuilder,
    cursor: TokenId,
    stack: Vec<NodeId>,
    changes: Vec<(TokenId, Token)>,
    speculating: bool,
    outcomes: Vec<(TokenId, bool)>,
    scanned_tokens: usize,
    functions_allowed: bool,
    body_kind: BodyKind,
    loop_state: LoopState,
    depth: u32,
    lookahead_depth: Cell<u32>,
    too_deep: Cell<bool>,
}

pub(crate) fn parse(scanned: Scanned, _: &Options) -> Result<Ast> {
    let mut parser = Parser {
        features: scanned.features,
        cursor: scanned.first_token,
        ast: AstBuilder::default(),
        stack: Vec::new(),
        changes: Vec::new(),
        speculating: false,
        outcomes: Vec::new(),
        scanned_tokens: scanned.tokens.len(),
        functions_allowed: true,
        body_kind: BodyKind::Sync,
        loop_state: LoopState::Outside,
        depth: 0,
        lookahead_depth: Cell::new(0),
        too_deep: Cell::new(false),
        scanned,
    };
    let unit = parser.unit();
    if parser.too_deep.get() {
        return parser.unsupported(parser.cursor, TOO_DEEP);
    }
    let ast = parser.ast.finish(parser.scanned, unit?);
    if ast.height > MOST_HEIGHT {
        return Err(Error::unsupported(0, TOO_DEEP));
    }
    Ok(ast)
}

impl Parser {
    fn token(&self, id: TokenId) -> &Token {
        &self.scanned.tokens[id.index()]
    }

    fn kind_of(&self, id: TokenId) -> TokenKind {
        self.token(id).kind
    }

    fn kind(&self) -> TokenKind {
        self.kind_of(self.cursor)
    }

    fn next_of(&self, id: TokenId) -> TokenId {
        self.token(id).next
    }

    fn kind_after(&self, id: TokenId) -> TokenKind {
        self.kind_of(self.next_of(id))
    }

    fn next_kind(&self) -> TokenKind {
        self.kind_after(self.cursor)
    }

    fn group_end(&self, id: TokenId) -> TokenId {
        self.scanned
            .groups
            .get(id.index())
            .copied()
            .flatten()
            .unwrap_or(self.scanned.eof)
    }

    fn after_group(&self, id: TokenId) -> TokenId {
        self.next_of(self.group_end(id))
    }

    fn lexeme(&self, id: TokenId) -> &str {
        let token = self.token(id);
        &self.scanned.source[token.offset as usize..token.end as usize]
    }

    fn at(&self, kind: TokenKind) -> bool {
        self.kind() == kind
    }

    fn bump(&mut self) -> TokenId {
        let token = self.cursor;
        self.cursor = self.next_of(token);
        token
    }

    fn eat(&mut self, kind: TokenKind) -> Option<TokenId> {
        self.at(kind).then(|| self.bump())
    }

    fn expect(&mut self, kind: TokenKind) -> Result<TokenId> {
        if self.at(kind) {
            Ok(self.bump())
        } else {
            let expected = kind.text().unwrap_or("another token");
            self.fail(format!("expected to find '{expected}'"))
        }
    }

    fn semicolon(&mut self) -> Result<TokenId> {
        self.expect(TokenKind::Semicolon)
    }

    fn error_at(&self, token: TokenId, message: impl Into<String>) -> Error {
        Error::syntax(self.token(token).offset, message)
    }

    fn fail_at<T>(&self, token: TokenId, message: impl Into<String>) -> Result<T> {
        Err(self.error_at(token, message))
    }

    fn fail<T>(&self, message: impl Into<String>) -> Result<T> {
        self.fail_at(self.cursor, message)
    }

    fn unexpected<T>(&self) -> Result<T> {
        self.unexpected_at(self.cursor)
    }

    fn unexpected_at<T>(&self, token: TokenId) -> Result<T> {
        if self.kind_of(token) == TokenKind::Eof {
            return self.fail_at(token, "unexpected end of the file");
        }
        self.fail_at(token, format!("unexpected text '{}'", self.lexeme(token)))
    }

    fn require(&self, enabled: bool, token: TokenId, feature: &str) -> Result<()> {
        if enabled {
            Ok(())
        } else {
            self.fail_at(
                token,
                format!("this requires the '{feature}' language feature"),
            )
        }
    }

    fn unsupported<T>(&self, token: TokenId, message: &str) -> Result<T> {
        Err(Error::unsupported(self.token(token).offset, message))
    }

    fn nested<T>(&mut self, parse: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.depth += 1;
        if self.depth > MOST_NESTING || self.too_deep.get() {
            return self.unsupported(self.cursor, TOO_DEEP);
        }
        let result = parse(self)?;
        self.depth -= 1;
        Ok(result)
    }

    fn add(&mut self, node: impl Into<Node>) -> NodeId {
        self.ast.add(node)
    }

    fn mark(&self) -> usize {
        self.stack.len()
    }

    fn finish_list(&mut self, mark: usize) -> NodeList {
        let list = self.ast.list(&self.stack[mark..]);
        self.stack.truncate(mark);
        list
    }

    fn change(&mut self, id: TokenId, token: Token) {
        if self.speculating {
            self.changes.push((id, *self.token(id)));
        }
        self.scanned.tokens[id.index()] = token;
    }

    fn split(&mut self, id: TokenId, len: u32, left: TokenKind, right: TokenKind) -> TokenId {
        let token = *self.token(id);
        let added = TokenId::new(self.scanned.tokens.len());
        let middle = token.offset + len;
        self.scanned.tokens.push(Token {
            kind: right,
            offset: middle,
            end: token.end,
            first_comment: token.first_comment + token.comment_count,
            comment_count: 0,
            next: token.next,
            previous: id,
        });
        self.scanned.groups.push(None);
        let following = Token {
            previous: added,
            ..*self.token(token.next)
        };
        self.change(token.next, following);
        self.change(
            id,
            Token {
                kind: left,
                end: middle,
                next: added,
                ..token
            },
        );
        added
    }

    fn split_brackets(&mut self) {
        let id = self.cursor;
        let close = self.split(id, 1, TokenKind::OpenBracket, TokenKind::CloseBracket);
        self.scanned.groups[id.index()] = Some(close);
    }

    fn close_angle(&mut self) -> Result<TokenId> {
        let kind = self.kind();
        match kind {
            TokenKind::Gt => {}
            _ if kinds::is_closer(kind) => {
                _ = self.split(self.cursor, 1, TokenKind::Gt, after_first_angle(kind));
            }
            _ => return self.fail("expected to find '>'"),
        }
        Ok(self.bump())
    }

    fn checkpoint(&self) -> Checkpoint {
        Checkpoint {
            cursor: self.cursor,
            tokens: self.scanned.tokens.len(),
            changes: self.changes.len(),
            nodes: self.ast.nodes.len(),
            children: self.ast.children.len(),
            token_children: self.ast.token_children.len(),
            stack: self.stack.len(),
            functions_allowed: self.functions_allowed,
            body_kind: self.body_kind,
            loop_state: self.loop_state,
            depth: self.depth,
        }
    }

    fn restore(&mut self, checkpoint: &Checkpoint) {
        while self.changes.len() > checkpoint.changes
            && let Some((id, token)) = self.changes.pop()
        {
            self.scanned.tokens[id.index()] = token;
        }
        self.scanned.tokens.truncate(checkpoint.tokens);
        self.scanned.groups.truncate(checkpoint.tokens);
        self.ast.nodes.truncate(checkpoint.nodes);
        self.ast.children.truncate(checkpoint.children);
        self.ast.token_children.truncate(checkpoint.token_children);
        self.stack.truncate(checkpoint.stack);
        self.cursor = checkpoint.cursor;
        self.functions_allowed = checkpoint.functions_allowed;
        self.body_kind = checkpoint.body_kind;
        self.loop_state = checkpoint.loop_state;
        self.depth = checkpoint.depth;
    }

    fn try_out(&mut self, parse: impl FnOnce(&mut Self) -> Result<bool>) -> Result<bool> {
        let checkpoint = self.checkpoint();
        let before = std::mem::replace(&mut self.speculating, true);
        let result = parse(self);
        self.restore(&checkpoint);
        self.speculating = before;
        match result {
            Err(Error::Unsupported { offset, message }) => {
                Err(Error::Unsupported { offset, message })
            }
            other => Ok(other.unwrap_or(false)),
        }
    }

    fn remembered(
        &mut self,
        token: TokenId,
        parse: impl FnOnce(&mut Self) -> Result<bool>,
    ) -> Result<bool> {
        if let Some(&(_, known)) = self.outcomes.iter().rev().find(|(id, _)| *id == token) {
            return Ok(known);
        }
        let outcome = self.try_out(parse)?;
        if token.index() < self.scanned_tokens {
            self.outcomes.push((token, outcome));
        }
        Ok(outcome)
    }

    fn with_functions<T>(
        &mut self,
        allowed: bool,
        parse: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        let before = std::mem::replace(&mut self.functions_allowed, allowed);
        let result = parse(self)?;
        self.functions_allowed = before;
        Ok(result)
    }

    fn is_word(&self) -> bool {
        is_word(self.kind())
    }
}
