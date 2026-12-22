use std::collections::{HashMap, HashSet};

use super::arena::{ChunkId, RuleId};
use super::builder::ChunkBuilder;
use super::comment::{Comment, CommentType};
use super::rule::Rule;
use super::{cost, ext};
use crate::ast::{Ast, Node, NodeId, NodeList};
use crate::token::{self, CommentKind, TokenId, TokenKind};
use crate::{Error, Options, Result};

pub(super) type Step<'a> = fn(&mut Visitor<'a>);

#[derive(Debug)]
pub(super) struct Visitor<'a> {
    pub(super) ast: &'a Ast,
    pub(super) builder: ChunkBuilder<'a>,
    pub(super) collection_splits: Vec<bool>,
    pub(super) block_rules: HashMap<TokenId, (RuleId, Option<ChunkId>)>,
    last_token: TokenId,
    suppressed_comments: HashSet<TokenId>,
    comments: Vec<Comment<'a>>,
    error: Option<Error>,
}

impl<'a> Visitor<'a> {
    pub(super) fn new(ast: &'a Ast, options: &Options) -> Self {
        Self {
            ast,
            builder: ChunkBuilder::new(options.page_width, options.indent, ast.tokens.len()),
            collection_splits: Vec::new(),
            block_rules: HashMap::new(),
            last_token: ast.first_token,
            suppressed_comments: HashSet::new(),
            comments: Vec::new(),
            error: None,
        }
    }

    pub(super) fn run(
        mut self,
        node: NodeId,
        line_ending: &str,
        is_compilation_unit: bool,
    ) -> Result<String> {
        self.visit(node);
        _ = self.write_preceding_comments(self.ast.next(self.ast.end(node)));
        match self.error {
            Some(error) => Err(error),
            None => self.builder.end(line_ending, is_compilation_unit),
        }
    }

    pub(super) fn fail(&mut self, node: NodeId, message: String) {
        if self.error.is_none() {
            self.error = Some(Error::unsupported(self.ast.offset(node), message));
        }
    }

    pub(super) fn list(&self, list: NodeList) -> &'a [NodeId] {
        self.ast.list(list)
    }

    pub(super) fn node(&self, node: NodeId) -> &'a Node {
        self.ast.node(node)
    }

    pub(super) fn visit(&mut self, id: NodeId) {
        let node = self.node(id);
        if !(self.visit_expression(id, node)
            || self.visit_statement(id, node)
            || self.visit_declaration(id, node)
            || self.visit_pattern(id, node))
        {
            self.fail(
                id,
                format!("{} is not part of this language version", node.name()),
            );
        }
    }

    pub(super) fn visit_opt(&mut self, node: Option<NodeId>) {
        if let Some(node) = node {
            self.visit(node);
        }
    }

    pub(super) fn visit_after(&mut self, before: Step<'a>, node: Option<NodeId>) {
        if let Some(node) = node {
            before(self);
            self.visit(node);
        }
    }

    pub(super) fn visit_before(&mut self, node: Option<NodeId>, after: Step<'a>) {
        if let Some(node) = node {
            self.visit(node);
            after(self);
        }
    }

    pub(super) fn visit_between(&mut self, nodes: &[NodeId], between: Step<'a>) {
        for (i, &node) in nodes.iter().enumerate() {
            if i > 0 {
                between(self);
            }
            self.visit(node);
        }
    }

    pub(super) fn visit_each_before(&mut self, nodes: NodeList, after: Step<'a>) {
        for &node in self.list(nodes) {
            self.visit(node);
            after(self);
        }
    }

    pub(super) fn visit_metadata(&mut self, metadata: NodeList) {
        self.visit_each_before(metadata, Self::newline);
    }

    pub(super) fn visit_comma_separated(&mut self, nodes: NodeList, between: Step<'a>) {
        for (i, &node) in self.list(nodes).iter().enumerate() {
            if i > 0 {
                between(self);
            }
            self.visit_with_next_comma(node);
        }
    }

    pub(super) fn visit_with_next_comma(&mut self, node: NodeId) {
        self.visit(node);
        let next = self.ast.next(self.ast.end(node));
        if self.ast.kind(next) == TokenKind::Comma {
            self.token(next);
        }
    }

    pub(super) fn write_comma_after(&mut self, node: NodeId) {
        self.token_opt(ext::comma_after(self.ast, node));
    }

    pub(super) fn simple_statement(&mut self, semicolon: TokenId, body: impl FnOnce(&mut Self)) {
        self.builder.nest_expression();
        body(self);
        self.token(semicolon);
        self.builder.unnest();
    }

    pub(super) fn before_block(&mut self, token: TokenId, rule: RuleId, chunk: Option<ChunkId>) {
        let previous = self.block_rules.get(&token).and_then(|&(_, chunk)| chunk);
        _ = self.block_rules.insert(token, (rule, chunk.or(previous)));
    }

    pub(super) fn begin_body(&mut self, left_bracket: TokenId, space: bool) {
        self.token(left_bracket);
        let known = if self.block_rules.is_empty() {
            None
        } else {
            self.block_rules.get(&left_bracket).copied()
        };
        let argument = if let Some((rule, chunk)) = known {
            self.builder.start_existing_rule(rule);
            chunk
        } else {
            self.builder.start_rule();
            None
        };
        self.builder.start_block(argument, true, space);
    }

    pub(super) fn end_body(&mut self, right_bracket: TokenId, force_split: bool) {
        let has_leading_newline = self.write_preceding_comments(right_bracket);
        self.builder.end_block(has_leading_newline || force_split);
        self.builder.end_rule();
        self.write_token_text(right_bracket);
    }

    pub(super) fn visit_body(&mut self, left: TokenId, nodes: NodeList, right: TokenId) {
        let nodes = self.list(nodes);
        if !ext::can_split(self.ast, nodes, right) {
            self.token(left);
            self.token(right);
            return;
        }
        self.begin_body(left, false);
        self.visit_body_contents(nodes);
        self.end_body(right, !nodes.is_empty());
    }

    pub(super) fn visit_body_contents(&mut self, nodes: &[NodeId]) {
        for (i, &node) in nodes.iter().enumerate() {
            self.visit(node);
            if i + 1 < nodes.len() {
                if ext::has_non_empty_body(self.ast, node) {
                    self.two_newlines();
                } else {
                    self.one_or_two_newlines();
                }
            }
        }
    }

    pub(super) fn visit_named_node(
        &mut self,
        name: TokenId,
        colon: TokenId,
        node: NodeId,
        rule: Option<RuleId>,
    ) {
        self.builder.nest_expression();
        self.builder.start_span();
        self.token(name);
        self.token(colon);
        if ext::is_collection_literal(self.node(node)) {
            self.space();
        } else {
            let split = self.solo_split_rule(cost::NORMAL);
            if let Some(rule) = rule {
                self.builder.arena.constrain_when_split(split, rule);
            }
        }
        self.visit(node);
        self.builder.end_span();
        self.builder.unnest();
    }

    pub(super) fn visit_assignment(&mut self, equals: TokenId, value: NodeId, nest: bool) {
        self.space();
        self.token(equals);
        if nest {
            self.builder.nest_expression_now(super::indent::EXPRESSION);
        }
        let cost = self.assignment_cost(value);
        _ = self.solo_split_rule(cost);
        self.builder.start_span();
        self.visit(value);
        self.builder.end_span();
        if nest {
            self.builder.unnest();
        }
    }

    pub(super) fn assignment_cost(&self, value: NodeId) -> u32 {
        match self.node(value) {
            Node::ListLiteral(_) | Node::SetOrMapLiteral(_) | Node::CascadeExpression(_) => {
                cost::ASSIGN_BLOCK
            }
            _ => cost::ASSIGN,
        }
    }

    pub(super) fn modifier(&mut self, modifier: Option<TokenId>) {
        self.token_before(modifier, Self::space);
    }

    pub(super) fn space(&mut self) {
        self.builder.write_space();
    }

    pub(super) fn newline(&mut self) {
        self.builder.write_newline();
    }

    pub(super) fn two_newlines(&mut self) {
        self.builder.write_newlines(true, false, false);
    }

    pub(super) fn split_or_newline(&mut self) {
        if self.lines_before_next_token() > 0 {
            self.builder.write_newlines(false, false, true);
        } else {
            _ = self.split();
        }
    }

    pub(super) fn split_or_two_newlines(&mut self) {
        if self.lines_before_next_token() > 1 {
            self.two_newlines();
        } else {
            _ = self.split();
        }
    }

    pub(super) fn one_or_two_newlines(&mut self) {
        let double = self.lines_before_next_token() > 1;
        self.builder.write_newlines(double, false, false);
    }

    fn lines_before_next_token(&self) -> usize {
        let next = self.ast.next(self.last_token);
        let next_offset = self
            .ast
            .comments_before(next)
            .first()
            .map_or(self.ast.token(next).offset, |comment| comment.offset);
        let end = self.ast.token(self.last_token).end;
        self.ast
            .line(next_offset)
            .saturating_sub(self.ast.line(end))
    }

    pub(super) fn split(&mut self) -> ChunkId {
        self.builder.split(true, true)
    }

    pub(super) fn soft_split(&mut self) {
        _ = self.split();
    }

    pub(super) fn zero_split(&mut self) -> ChunkId {
        self.builder.split(true, false)
    }

    pub(super) fn solo_split_rule(&mut self, cost: u32) -> RuleId {
        let rule = self.builder.start_new_rule(Rule::simple(cost));
        _ = self.split();
        self.builder.end_rule();
        rule
    }

    pub(super) fn solo_split(&mut self) {
        _ = self.solo_split_rule(cost::NORMAL);
    }

    pub(super) fn solo_zero_split(&mut self) {
        self.builder.start_rule();
        _ = self.zero_split();
        self.builder.end_rule();
    }

    pub(super) fn token(&mut self, token: TokenId) {
        _ = self.write_preceding_comments(token);
        self.write_token_text(token);
    }

    pub(super) fn token_opt(&mut self, token: Option<TokenId>) {
        if let Some(token) = token {
            self.token(token);
        }
    }

    pub(super) fn token_after(&mut self, before: Step<'a>, token: Option<TokenId>) {
        if let Some(token) = token {
            _ = self.write_preceding_comments(token);
            before(self);
            self.write_token_text(token);
        }
    }

    pub(super) fn token_before(&mut self, token: Option<TokenId>, after: Step<'a>) {
        if let Some(token) = token {
            self.token(token);
            after(self);
        }
    }

    pub(super) fn write_token_text(&mut self, token: TokenId) {
        self.write_text(self.ast.lexeme(token), token);
    }

    pub(super) fn write_text(&mut self, text: &'a str, token: TokenId) {
        self.builder.write(text);
        self.last_token = token;
    }

    pub(super) fn suppress_comments_before(&mut self, token: TokenId) {
        _ = self.suppressed_comments.insert(token);
    }

    pub(super) fn write_preceding_comments(&mut self, token: TokenId) -> bool {
        let ast = self.ast;
        let sources = ast.comments_before(token);
        if sources.is_empty() || self.suppressed_comments.contains(&token) {
            return false;
        }
        let token_line = line(ast, ast.token(token).offset);
        let previous = ast.token(ast.previous(token));
        let mut previous_line = if token == ast.first_token {
            line(ast, sources[0].offset)
        } else if previous.kind == TokenKind::ScriptTag {
            token_line
        } else {
            line(ast, previous.end)
        };
        let mut comments = std::mem::take(&mut self.comments);
        comments.clear();
        for (i, source) in sources.iter().enumerate() {
            comments.push(read_comment(
                ast,
                source,
                i == 0,
                (previous_line, token_line),
            ));
            previous_line = line(ast, source.end);
        }
        self.builder
            .write_comments(&mut comments, token_line - previous_line, ast.lexeme(token));
        let starts_line = comments[0].lines_before > 0;
        self.comments = comments;
        starts_line
    }

    pub(super) fn write_string_literal(&mut self, string: TokenId) {
        _ = self.write_preceding_comments(string);
        let lexeme = self.ast.lexeme(string);
        let Some((first, mut rest)) = split_line(lexeme) else {
            self.write_text(lexeme, string);
            return;
        };
        self.write_first_string_line(first, string);
        loop {
            let next = split_line(rest);
            self.builder.write_newlines(false, true, true);
            self.builder
                .write_without_merging(next.map_or(rest, |(line, _)| line));
            let Some((_, following)) = next else {
                return;
            };
            rest = following;
        }
    }

    fn write_first_string_line(&mut self, line: &'a str, token: TokenId) {
        let quote_end = usize::from(line.starts_with('r')) + 3;
        let quotes = line.get(quote_end - 3..quote_end);
        let is_multiline = matches!(quotes, Some("'''" | "\"\"\""));
        let backslashes = line
            .get(quote_end..)
            .filter(|rest| is_multiline && !rest.is_empty())
            .and_then(count_escaped_whitespace);
        let Some(backslashes) = backslashes else {
            self.write_text(line, token);
            return;
        };
        self.write_text(&line[..quote_end], token);
        for i in 0..backslashes {
            self.builder.append(if i == 0 { "\\" } else { " \\" });
        }
    }
}

fn line(ast: &Ast, offset: u32) -> i64 {
    i64::try_from(ast.line(offset)).unwrap_or(i64::MAX)
}

fn read_comment<'a>(
    ast: &'a Ast,
    source: &token::Comment,
    is_first: bool,
    (previous_line, token_line): (i64, i64),
) -> Comment<'a> {
    let comment_line = line(ast, source.offset);
    let text = ast
        .comment_text(source)
        .trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    let is_line_doc = text.starts_with("///") && !text.starts_with("////");
    let mut comment = Comment {
        text,
        kind: CommentType::Block,
        lines_before: comment_line - previous_line,
        flush_left: ast.line_starts.binary_search(&source.offset).is_ok(),
    };
    if is_line_doc {
        comment.flush_left = false;
        if is_first {
            comment.lines_before = 2;
        }
    }
    if is_line_doc || (text.starts_with("/**") && text != "/**/") {
        comment.kind = CommentType::Doc;
    } else if source.kind == CommentKind::SingleLine {
        comment.kind = CommentType::Line;
    } else if comment_line == previous_line || comment_line == token_line {
        comment.kind = CommentType::InlineBlock;
    }
    comment
}

fn split_line(text: &str) -> Option<(&str, &str)> {
    let end = text.find(['\n', '\r'])?;
    let rest = &text[end..];
    let rest = rest.strip_prefix("\r\n").unwrap_or_else(|| &rest[1..]);
    Some((&text[..end], rest))
}

fn count_escaped_whitespace(text: &str) -> Option<usize> {
    let mut backslashes = 0;
    let mut bytes = text.bytes();
    while let Some(mut byte) = bytes.next() {
        if byte == b'\\' {
            backslashes += 1;
            match bytes.next() {
                Some(next) => byte = next,
                None => break,
            }
        }
        if byte != b' ' && byte != b'\t' {
            return None;
        }
    }
    Some(backslashes)
}
