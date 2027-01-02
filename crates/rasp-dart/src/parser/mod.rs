mod declarations;
mod expressions;
mod functions;
#[cfg(test)]
mod growth;
mod kinds;
mod literals;
mod lookahead;
mod members;
mod modifiers;
mod names;
mod patterns;
mod speculation;
mod statements;
mod types;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::time::Duration;

use rasp_write::watched_time;

use kinds::{after_first_angle, is_word};

use crate::ast::{Ast, AstBuilder, Node, NodeId, NodeList, Scanned};
use crate::options::Features;
use crate::token::{Token, TokenId, TokenKind};
use crate::{Error, Options, Result};

const MOST_NESTING: u32 = 4000;
const MOST_HEIGHT: usize = 4000;
const STEPS_PER_CHECK: u64 = 1024;
const MOST_WASTED_PER_TOKEN: u64 = 64;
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

type TokenMap<K, V> = HashMap<K, V, BuildHasherDefault<TokenHasher>>;

#[derive(Default)]
struct TokenHasher(u64);

impl Hasher for TokenHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u32(u32::from(byte));
        }
    }

    fn write_u8(&mut self, value: u8) {
        self.write_u32(u32::from(value));
    }

    fn write_u32(&mut self, value: u32) {
        self.0 = (self.0 ^ u64::from(value))
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .rotate_left(29);
    }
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
    steps: u64,
    wasted: u64,
    #[cfg(test)]
    reads: (u64, u64),
}

pub(super) struct Parser {
    scanned: Scanned,
    features: Features,
    ast: AstBuilder,
    cursor: TokenId,
    stack: Vec<NodeId>,
    changes: Vec<(TokenId, Token)>,
    speculating: bool,
    outcomes: TokenMap<TokenId, bool>,
    kept: Vec<speculation::Kept>,
    before_colon: Vec<bool>,
    types: RefCell<TokenMap<(u32, u8), lookahead::TypeShape>>,
    arguments: RefCell<TokenMap<(u32, u8), Option<lookahead::AngleShape>>>,
    scanned_tokens: usize,
    functions_allowed: bool,
    body_kind: BodyKind,
    loop_state: LoopState,
    depth: u32,
    lookahead_depth: Cell<u32>,
    too_deep: Cell<bool>,
    deadline: Option<Duration>,
    steps: Cell<u64>,
    wasted: u64,
    late: Cell<bool>,
    #[cfg(test)]
    reads: Cell<u64>,
    #[cfg(test)]
    wasted_reads: u64,
}

pub(crate) fn parse(scanned: Scanned, options: &Options) -> Result<Ast> {
    Parser::new(scanned, options).run()
}

#[cfg(test)]
fn count_reads(source: &str, options: &Options) -> (u64, u64, Result<()>) {
    let scanned = match crate::scanner::scan(source, &options.features()) {
        Ok(scanned) => scanned,
        Err(error) => return (1, 0, Err(error)),
    };
    let mut parser = Parser::new(scanned, options);
    let result = parser.whole_file().map(|_| ());
    (
        parser.reads.get() - parser.wasted_reads,
        parser.wasted_reads,
        result,
    )
}

impl Parser {
    fn new(scanned: Scanned, options: &Options) -> Self {
        Self {
            features: scanned.features,
            cursor: scanned.first_token,
            ast: AstBuilder::default(),
            stack: Vec::new(),
            changes: Vec::new(),
            speculating: false,
            outcomes: TokenMap::default(),
            kept: Vec::new(),
            before_colon: Vec::new(),
            types: RefCell::default(),
            arguments: RefCell::default(),
            scanned_tokens: scanned.tokens.len(),
            functions_allowed: true,
            body_kind: BodyKind::Sync,
            loop_state: LoopState::Outside,
            depth: 0,
            lookahead_depth: Cell::new(0),
            too_deep: Cell::new(false),
            deadline: options.deadline,
            steps: Cell::new(0),
            wasted: 0,
            late: Cell::new(false),
            #[cfg(test)]
            reads: Cell::new(0),
            #[cfg(test)]
            wasted_reads: 0,
            scanned,
        }
    }

    fn run(mut self) -> Result<Ast> {
        let unit = self.whole_file()?;
        let ast = self.ast.finish(self.scanned, unit);
        if ast.height > MOST_HEIGHT {
            return Err(Error::unsupported(0, TOO_DEEP));
        }
        Ok(ast)
    }

    fn whole_file(&mut self) -> Result<NodeId> {
        let unit = self.unit();
        if self.late.get() {
            return Err(Error::TimedOut);
        }
        if self.too_deep.get() {
            return self.unsupported(self.cursor, TOO_DEEP);
        }
        unit
    }

    fn is_late(&self) -> bool {
        let steps = self.steps.get() + 1;
        self.steps.set(steps);
        if steps.is_multiple_of(STEPS_PER_CHECK)
            && self
                .deadline
                .is_some_and(|deadline| watched_time() >= deadline)
        {
            self.late.set(true);
        }
        #[cfg(test)]
        if self.reads.get() > growth::MOST_READS {
            self.late.set(true);
        }
        self.late.get()
    }

    fn token(&self, id: TokenId) -> &Token {
        #[cfg(test)]
        self.reads.set(self.reads.get() + 1);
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
        if self.is_late() {
            return Err(Error::TimedOut);
        }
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
