mod annotations;
mod control;
mod declarations;
mod expressions;
mod members;
mod sets;
mod statements;
mod types;

use crate::budget::{Budget, Limit};
use crate::builder::{Binder, Builder, Chunk, Frame, Leaves, Marker, Output};
use crate::kdoc::Documentation;
use crate::kind::{
    AS_SAFE, BAD_CHARACTER, BLOCK, COMMENTS, EOL_OR_SEMICOLON, ERROR_ELEMENT, IDENTIFIER, KDOC,
    Kind, KindSet, LBRACE, NOT_IN, NOT_IS, RBRACE, SEMICOLON, VAL_KEYWORD, VAR_KEYWORD,
    WHITE_SPACE,
};
use crate::lexer::{HARD_KEYWORDS, SOFT_KEYWORDS, keyword, offset};
use crate::tree::{Node, Tree};

const MAX_DEPTH: u32 = 2000;

pub const TOO_COMPLEX: &str = "The code is nested too deeply to parse";

struct Parser<'a> {
    builder: Builder<'a>,
    closing: Vec<u32>,
    by_clause: Option<usize>,
    depth: u32,
}

struct Comments<'a> {
    documentation: Documentation<'a>,
}

impl Leaves for Comments<'_> {
    fn leaf(&mut self, tree: &mut Tree, kind: Kind, range: (usize, usize)) -> Node {
        if kind == KDOC {
            self.documentation.parse(tree, range)
        } else {
            tree.new_source_leaf(kind, range.0, range.1)
        }
    }
}

#[must_use]
pub fn parse(text: &str, script: bool) -> Tree {
    parse_within(text, script, &mut Budget::default()).unwrap_or_else(|_| too_complex(text))
}

pub(crate) fn parse_within(text: &str, script: bool, budget: &mut Budget) -> Result<Tree, Limit> {
    if u32::try_from(text.len()).is_err() {
        return Ok(too_complex(text));
    }
    let mut builder = Builder::new(text, *budget);
    builder.lex(0, text.len());
    builder.start(true);
    let closing = matching_braces(&builder.tokens.kinds);
    let mut parser = Parser {
        builder,
        closing,
        by_clause: None,
        depth: 0,
    };
    if script {
        parser.parse_script();
    } else {
        parser.parse_file();
    }
    let tree = parser.build();
    budget.join(parser.builder.limits())?;
    budget.check(tree.memory() + parser.builder.tokens.memory())?;
    Ok(if parser.builder.has_failed() || tree.has_crashed() {
        too_complex(text)
    } else {
        tree
    })
}

fn too_complex(text: &str) -> Tree {
    let mut tree = Tree::new(text);
    let error = tree.new_error(ERROR_ELEMENT, TOO_COMPLEX);
    let leaf = tree.new_source_leaf(BAD_CHARACTER, 0, text.len());
    tree.append(error, leaf);
    let root = tree.root();
    tree.append(root, error);
    tree
}

fn matching_braces(kinds: &[Kind]) -> Vec<u32> {
    let mut closing = vec![u32::MAX; kinds.len()];
    let mut open = Vec::new();
    for (index, kind) in kinds.iter().enumerate() {
        if *kind == LBRACE {
            open.push(index);
        } else if *kind == RBRACE
            && let Some(end) = open.pop().and_then(|start| closing.get_mut(start))
        {
            *end = offset(index);
        }
    }
    closing
}

impl Parser<'_> {
    fn build(&mut self) -> Tree {
        let mut tree = Tree::new(self.builder.text);
        let mut stack = Vec::new();
        let mut leaves = Comments {
            documentation: Documentation::new(self.builder.text, *self.builder.limits()),
        };
        let mut frames = vec![self.builder.frame(tree.root(), (0, 0))];
        while let Some(frame) = frames.last_mut() {
            let mut out = Output {
                tree: &mut tree,
                stack: &mut stack,
                leaves: &mut leaves,
            };
            if let Some(chunk) = self.builder.bind(frame, &mut out) {
                let node = tree.new_composite(chunk.kind);
                frames.push(self.parse_chunk(&chunk, node));
            } else {
                let node = frame.node();
                frames.pop();
                if let Some(parent) = frames.last() {
                    tree.append(parent.node(), node);
                }
            }
        }
        leaves.documentation.report(self.builder.limits());
        tree
    }

    fn parse_chunk(&mut self, chunk: &Chunk, node: Node) -> Frame {
        let sizes = self.builder.sizes();
        self.builder.enter(chunk.begin, chunk.end);
        self.by_clause = None;
        self.depth = 0;
        if chunk.kind == BLOCK {
            self.parse_block(false);
        } else {
            self.parse_function_literal(false, false);
        }
        self.builder.frame(node, sizes)
    }

    fn descend(&mut self) -> bool {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            self.builder.fail();
        }
        !self.builder.has_failed()
    }

    const fn ascend(&mut self) {
        self.depth -= 1;
    }

    fn mark(&mut self) -> Marker {
        self.builder.mark()
    }

    fn done(&mut self, marker: Marker, kind: Kind) {
        self.builder.done(marker, kind);
    }

    fn done_if(&mut self, marker: Marker, kind: Kind, condition: bool) {
        if condition {
            self.builder.done(marker, kind);
        } else {
            self.builder.drop(marker);
        }
    }

    fn discard(&mut self, marker: Marker) {
        self.builder.drop(marker);
    }

    fn rollback(&mut self, marker: Marker) {
        self.builder.rollback(marker);
    }

    fn error_if(&mut self, marker: Marker, condition: bool, message: &'static str) {
        if condition {
            self.builder.error_marker(marker, message);
        } else {
            self.builder.drop(marker);
        }
    }

    fn done_declaration(&mut self, marker: Marker, kind: Kind, plain_comments: bool) {
        self.builder.done(marker, kind);
        let binder = if plain_comments {
            Binder::PrecedingComments
        } else {
            Binder::PrecedingDocComments
        };
        self.builder.bind_start(marker, binder);
        self.builder.bind_end(marker, Binder::TrailingComments);
    }

    fn eof(&mut self) -> bool {
        self.builder.eof()
    }

    fn kind(&mut self) -> Kind {
        self.builder.kind()
    }

    fn look_ahead(&mut self, steps: usize) -> Kind {
        self.builder.look_ahead(steps)
    }

    fn advance(&mut self) {
        self.builder.advance();
    }

    fn advance_by(&mut self, count: usize) {
        for _ in 0..count {
            self.builder.advance();
        }
    }

    fn at(&mut self, expected: Kind) -> bool {
        let kind = self.builder.kind();
        if kind == expected {
            return true;
        }
        let remapped = if kind == IDENTIFIER {
            self.builder.soft() == expected
        } else {
            expected == IDENTIFIER && SOFT_KEYWORDS.contains(kind)
        };
        if remapped {
            self.builder.remap(expected);
        }
        remapped
    }

    fn at_line_end(&mut self) -> bool {
        self.eof() || self.kind() == SEMICOLON || self.builder.newline_before()
    }

    fn at_set(&mut self, set: &KindSet) -> bool {
        let kind = self.builder.kind();
        if set.contains(kind) || (set.contains(EOL_OR_SEMICOLON) && self.at_line_end()) {
            return true;
        }
        if kind == IDENTIFIER {
            let soft = self.builder.soft();
            if soft != IDENTIFIER && set.contains(soft) {
                self.builder.remap(soft);
                return true;
            }
        } else if set.contains(IDENTIFIER) && SOFT_KEYWORDS.contains(kind) {
            self.builder.remap(IDENTIFIER);
            return true;
        }
        false
    }

    fn at_property_keyword(&mut self) -> bool {
        matches!(self.kind(), VAL_KEYWORD | VAR_KEYWORD)
    }

    fn after_trivia(&self) -> bool {
        let kind = self.builder.raw_back(1);
        kind == WHITE_SPACE || COMMENTS.contains(kind)
    }

    fn last_token(&self) -> Kind {
        let mut steps = 1;
        loop {
            let kind = self.builder.raw_back(steps);
            if kind != WHITE_SPACE && !COMMENTS.contains(kind) {
                return kind;
            }
            steps += 1;
        }
    }

    fn consume(&mut self, kind: Kind) -> bool {
        let found = self.at(kind);
        if found {
            self.advance();
        }
        found
    }

    fn accept(&mut self, kind: Kind) -> bool {
        let found = self.consume(kind);
        if !found && kind == IDENTIFIER && self.builder.current_text() == "`" {
            self.advance();
        }
        found
    }

    fn expect(&mut self, kind: Kind, message: &'static str) -> bool {
        let found = self.accept(kind);
        if !found {
            self.error(message);
        }
        found
    }

    fn expect_or_recover(&mut self, kind: Kind, message: &'static str, set: &KindSet) -> bool {
        let found = self.accept(kind);
        if !found {
            self.error_with_recovery(message, set);
        }
        found
    }

    fn error(&mut self, message: &'static str) {
        self.builder.error(message);
    }

    fn error_with_recovery(&mut self, message: &'static str, set: &KindSet) {
        let kind = self.kind();
        if matches!(kind, LBRACE | RBRACE)
            || set.contains(kind)
            || (set.contains(EOL_OR_SEMICOLON) && self.at_line_end())
        {
            self.error(message);
        } else {
            self.error_and_advance(message, 1);
        }
    }

    fn error_and_advance(&mut self, message: &'static str, count: usize) {
        let marker = self.mark();
        self.advance_by(count);
        self.builder.error_marker(marker, message);
    }

    fn skip_until(&mut self, set: &KindSet) {
        let stop_at_line_end = set.contains(EOL_OR_SEMICOLON);
        while !self.eof() {
            let kind = self.kind();
            if set.contains(kind) || (stop_at_line_end && self.at_line_end()) {
                break;
            }
            self.advance();
        }
    }

    fn error_until(&mut self, message: &'static str, set: &KindSet) {
        let marker = self.mark();
        self.skip_until(set);
        self.builder.error_marker(marker, message);
    }

    fn disable_newlines(&mut self) {
        self.builder.push_newlines(false);
    }

    fn enable_newlines(&mut self) {
        self.builder.push_newlines(true);
    }

    fn restore_newlines(&mut self) {
        self.builder.pop_newlines();
    }

    fn hard_keyword(&mut self) -> Option<Kind> {
        let kind = match self.builder.current_text() {
            "NOT_IN" => NOT_IN,
            "NOT_IS" => NOT_IS,
            "AS_SAFE" => AS_SAFE,
            text => keyword(text),
        };
        HARD_KEYWORDS.contains(kind).then_some(kind)
    }
}
