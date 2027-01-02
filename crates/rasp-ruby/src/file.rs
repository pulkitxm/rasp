use std::cell::OnceCell;

use rustc_hash::FxHashMap;

use crate::alignment::string_ranges;
use crate::ast::{LocKey, Node, Tree};
use crate::cover::Cover;
use crate::kind::Kind;
use crate::outline::Outline;
use crate::rewriter::Ranged;
use crate::source::{Range, RubyStr, Source, is_space};
use crate::tokens::Token;
use crate::variables::Variables;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Comment<'a> {
    pub range: Range<'a>,
}

impl<'a> Comment<'a> {
    #[must_use]
    pub fn text(self) -> &'a str {
        self.range.source()
    }
    #[must_use]
    pub fn line(self) -> usize {
        self.range.line()
    }
    #[must_use]
    pub fn is_document(self) -> bool {
        self.text().starts_with("=begin")
    }
}

impl<'a> Ranged<'a> for Comment<'a> {
    fn as_range(&self) -> Range<'a> {
        self.range
    }
}

impl Token {
    #[must_use]
    pub fn is(&self, kind: &str) -> bool {
        self.kind == kind
    }
    #[must_use]
    pub fn range<'a>(&self, src: &'a Source) -> Range<'a> {
        src.range(self.begin as usize, self.end as usize)
    }
    #[must_use]
    pub fn is_comment(&self) -> bool {
        self.kind == "tCOMMENT"
    }
    #[must_use]
    pub fn is_semicolon(&self) -> bool {
        self.kind == "tSEMI"
    }
    #[must_use]
    pub fn is_left_array_bracket(&self) -> bool {
        self.kind == "tLBRACK"
    }
    #[must_use]
    pub fn is_left_ref_bracket(&self) -> bool {
        self.kind == "tLBRACK2"
    }
    #[must_use]
    pub fn is_left_bracket(&self) -> bool {
        matches!(self.kind, "tLBRACK" | "tLBRACK2")
    }
    #[must_use]
    pub fn is_right_bracket(&self) -> bool {
        self.kind == "tRBRACK"
    }
    #[must_use]
    pub fn is_left_brace(&self) -> bool {
        self.kind == "tLBRACE"
    }
    #[must_use]
    pub fn is_left_curly_brace(&self) -> bool {
        matches!(self.kind, "tLCURLY" | "tLAMBEG")
    }
    #[must_use]
    pub fn is_right_curly_brace(&self) -> bool {
        self.kind == "tRCURLY"
    }
    #[must_use]
    pub fn is_left_parens(&self) -> bool {
        matches!(self.kind, "tLPAREN" | "tLPAREN2")
    }
    #[must_use]
    pub fn is_right_parens(&self) -> bool {
        self.kind == "tRPAREN"
    }
    #[must_use]
    pub fn is_comma(&self) -> bool {
        self.kind == "tCOMMA"
    }
    #[must_use]
    pub fn is_dot(&self) -> bool {
        self.kind == "tDOT"
    }
    #[must_use]
    pub fn is_regexp_dots(&self) -> bool {
        matches!(self.kind, "tDOT2" | "tDOT3")
    }
    #[must_use]
    pub fn is_rescue_modifier(&self) -> bool {
        self.kind == "kRESCUE_MOD"
    }
    #[must_use]
    pub fn is_end(&self) -> bool {
        self.kind == "kEND"
    }
    #[must_use]
    pub fn is_equal_sign(&self) -> bool {
        matches!(self.kind, "tEQL" | "tOP_ASGN")
    }
    #[must_use]
    pub fn is_new_line(&self) -> bool {
        self.kind == "tNL"
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Heredoc<'a> {
    pub(crate) opening: Range<'a>,
    pub(crate) body: Range<'a>,
    pub(crate) text: Range<'a>,
    pub(crate) terminator: Range<'a>,
}

impl<'a> Heredoc<'a> {
    fn new(node: Node<'a>) -> Option<Self> {
        let terminator = node.loc(LocKey::HeredocEnd)?;
        let body = node.loc(LocKey::HeredocBody)?;
        Some(Self {
            opening: node.range(),
            body,
            text: body.join(terminator),
            terminator,
        })
    }
}

#[derive(Debug)]
pub struct SourceFile<'a> {
    pub src: &'a Source,
    pub root: Option<Node<'a>>,
    pub tokens: &'a [Token],
    pub comments: Vec<Comment<'a>>,
    ambiguous: &'a [(u32, u32)],
    line_count: usize,
    comment_lines: FxHashMap<usize, usize>,
    code_lines: OnceCell<Vec<bool>>,
    associated: OnceCell<FxHashMap<u32, Vec<usize>>>,
    lexed: OnceCell<Vec<Token>>,
    variables: OnceCell<Variables<'a>>,
    outline: OnceCell<Outline<'a>>,
    string_ranges: OnceCell<Cover>,
    documents: OnceCell<Vec<Range<'a>>>,
    heredocs: OnceCell<Vec<Heredoc<'a>>>,
    next_code_lines: OnceCell<Vec<Option<usize>>>,
    statements: OnceCell<FxHashMap<usize, (usize, Node<'a>)>>,
}

crate::regexes! {
    MAGIC_COMMENT = r"^#\s*(-\*-|)\s*(frozen_string_literal|warn_indent|warn_past_scope):.*\1$";
    ENCODING = r"[\s#](en)?coding\s*[:=]\s*[A-Za-z0-9_-]+";
}

impl<'a> SourceFile<'a> {
    #[must_use]
    pub fn new(
        src: &'a Source,
        tree: Option<&'a Tree<'a>>,
        tokens: &'a [Token],
        comments: &[(u32, u32)],
    ) -> Self {
        let comments: Vec<_> = comments
            .iter()
            .map(|&(begin, end)| Comment {
                range: src.range(begin as usize, end as usize),
            })
            .collect();
        let last = tokens
            .last()
            .map_or(src.line_count(), |t| src.line_of(t.begin as usize));
        let line_count = if src.text.contains("__END__") {
            (last + 1..=src.line_count())
                .find(|&line| src.line(line) == "__END__")
                .map_or(src.line_count(), |line| line - 1)
        } else {
            src.line_count()
        };
        Self {
            src,
            root: tree.and_then(Tree::root),
            ambiguous: tree.map_or(&[], |tree| &tree.ambiguous),
            tokens,
            line_count,
            comment_lines: comments
                .iter()
                .enumerate()
                .map(|(index, comment)| (comment.line(), index))
                .collect(),
            comments,
            code_lines: OnceCell::new(),
            associated: OnceCell::new(),
            lexed: OnceCell::new(),
            variables: OnceCell::new(),
            outline: OnceCell::new(),
            string_ranges: OnceCell::new(),
            documents: OnceCell::new(),
            heredocs: OnceCell::new(),
            next_code_lines: OnceCell::new(),
            statements: OnceCell::new(),
        }
    }

    #[must_use]
    pub fn path(&self) -> &'a str {
        &self.src.path
    }

    #[must_use]
    pub const fn line_count(&self) -> usize {
        self.line_count
    }

    #[must_use]
    pub fn line(&self, number: usize) -> &'a str {
        if number > self.line_count {
            return "";
        }
        self.src.line(number)
    }

    pub fn lines(&self) -> impl DoubleEndedIterator<Item = (usize, &'a str)> + use<'a> {
        let src = self.src;
        (1..=self.line_count).map(move |number| (number, src.line(number)))
    }

    #[must_use]
    pub fn range(&self, begin: usize, end: usize) -> Range<'a> {
        self.src.range(begin, end)
    }

    pub fn ambiguous_prefixes(&self) -> impl Iterator<Item = Range<'a>> + use<'a> {
        let src = self.src;
        self.ambiguous
            .iter()
            .map(move |&(begin, end)| src.range(begin as usize, end as usize))
    }

    #[must_use]
    pub fn comment_at_line(&self, line: usize) -> Option<Comment<'a>> {
        self.comment_lines
            .get(&line)
            .map(|&index| self.comments[index])
    }

    #[must_use]
    pub fn is_line_with_comment(&self, line: usize) -> bool {
        self.comment_lines.contains_key(&line)
    }

    #[must_use]
    pub fn comments_in_lines(&self, first: usize, last: usize) -> Vec<Comment<'a>> {
        (first..=last)
            .filter_map(|line| self.comment_at_line(line))
            .collect()
    }

    #[must_use]
    pub fn contains_comment(&self, at: impl Ranged<'a>) -> bool {
        let range = at.as_range();
        (range.line()..=range.last_line()).any(|line| self.is_line_with_comment(line))
    }

    #[must_use]
    pub fn line_indentation(&self, line: usize) -> usize {
        self.line(line).indentation()
    }

    pub(crate) fn has_document_comment_within(&self, range: Range<'a>) -> bool {
        let documents = self.documents.get_or_init(|| {
            let documents = self.comments.iter().filter(|c| c.is_document());
            documents.map(|comment| comment.range).collect()
        });
        let next = documents.partition_point(|document| document.begin < range.begin);
        documents
            .get(next)
            .is_some_and(|document| range.contains(*document))
    }

    pub(crate) fn heredocs(&self) -> &[Heredoc<'a>] {
        self.heredocs.get_or_init(|| {
            let nodes = self.root.into_iter().flat_map(Node::each_node);
            let mut heredocs: Vec<_> = nodes.filter_map(Heredoc::new).collect();
            heredocs.sort_by_key(|heredoc| heredoc.terminator.begin);
            heredocs
        })
    }

    pub(crate) fn string_ranges(&self) -> &Cover {
        self.string_ranges
            .get_or_init(|| self.root.map(string_ranges).unwrap_or_default())
    }

    fn first_token_index(&self, range: Range<'a>) -> usize {
        self.tokens.partition_point(|t| t.begin < range.begin)
    }

    fn last_token_index(&self, range: Range<'a>) -> usize {
        self.tokens.partition_point(|t| t.end < range.end)
    }

    #[must_use]
    pub fn tokens_within(&self, at: impl Ranged<'a>) -> &'a [Token] {
        let range = at.as_range();
        let first = self.first_token_index(range);
        let last = (self.last_token_index(range) + 1).min(self.tokens.len());
        self.tokens.get(first..last).unwrap_or_default()
    }

    pub(crate) fn outline(&self) -> &Outline<'a> {
        self.outline.get_or_init(|| Outline::new(self.root))
    }

    #[must_use]
    pub fn variables(&self) -> &Variables<'a> {
        self.variables.get_or_init(|| Variables::new(self.root))
    }

    #[must_use]
    pub fn lexed_tokens(&self) -> &[Token] {
        self.lexed.get_or_init(|| {
            let mut out = Vec::with_capacity(self.tokens.len());
            self.lex_order(self.tokens, &mut out);
            let mut index = 1;
            while index < out.len() {
                let newline = out[index - 1];
                if newline.kind == "tNL" {
                    let before = if index > 1 { out[index - 2] } else { newline };
                    let mut line = self.token_line(&newline).max(self.token_line(&before));
                    while out.get(index).is_some_and(|t| {
                        t.is_comment()
                            && self.token_line(t) == line + 1
                            && self.src.char(t.begin as usize) == Some('#')
                    }) {
                        out.swap(index - 1, index);
                        index += 1;
                        line += 1;
                    }
                }
                index += 1;
            }
            out
        })
    }

    fn lex_order(&self, tokens: &[Token], out: &mut Vec<Token>) {
        let mut index = 0;
        let mut body = 0;
        while let Some(token) = tokens.get(index) {
            out.push(*token);
            index += 1;
            let text = token.range(self.src).source();
            if !matches!(token.kind, "tSTRING_BEG" | "tXSTRING_BEG") || !text.starts_with("<<") {
                continue;
            }
            let name = text
                .trim_start_matches("<<")
                .trim_start_matches(['-', '~'])
                .trim_matches(['"', '\'', '`']);
            let next_line = self.src.line_end(self.token_line(token)) + 1;
            let first = index.max(body)
                + tokens[index.max(body)..].partition_point(|t| (t.begin as usize) < next_line);
            let Some(length) = tokens[first..]
                .iter()
                .position(|t| t.kind == "tSTRING_END" && t.range(self.src).source().trim() == name)
            else {
                continue;
            };
            body = first + length + 1;
            self.lex_order(&tokens[first..body], out);
            let line_end =
                index + tokens[index..].partition_point(|t| (t.begin as usize) < next_line);
            if tokens[index..line_end].iter().any(|t| {
                matches!(t.kind, "tSTRING_BEG" | "tXSTRING_BEG")
                    && t.range(self.src).source().starts_with("<<")
            }) {
                continue;
            }
            out.extend_from_slice(&tokens[index..line_end]);
            index = body;
        }
    }

    #[must_use]
    pub fn first_token_of(&self, at: impl Ranged<'a>) -> Option<&'a Token> {
        self.tokens.get(self.first_token_index(at.as_range()))
    }

    #[must_use]
    pub fn last_token_of(&self, at: impl Ranged<'a>) -> Option<&'a Token> {
        self.tokens.get(self.last_token_index(at.as_range()))
    }

    #[must_use]
    pub fn token_line(&self, token: &Token) -> usize {
        self.src.line_of(token.begin as usize)
    }

    #[must_use]
    pub fn token_column(&self, token: &Token) -> usize {
        self.src.column_of(token.begin as usize)
    }

    #[must_use]
    pub fn has_space_after(&self, token: &Token) -> bool {
        self.src.char(token.end as usize).is_some_and(is_space)
    }

    #[must_use]
    pub fn has_space_before(&self, token: &Token) -> bool {
        self.src
            .char((token.begin as usize).saturating_sub(1))
            .is_some_and(is_space)
    }

    #[must_use]
    pub fn is_comment_only_line(&self, line: usize) -> bool {
        let lines = self.code_lines.get_or_init(|| {
            let mut lines = vec![false; self.src.line_count() + 2];
            for token in self.tokens.iter().filter(|t| !t.is_comment()) {
                lines[self.token_line(token)] = true;
            }
            lines
        });
        !lines.get(line).copied().unwrap_or(false)
    }

    pub(crate) fn code_line_from(&self, line: usize) -> Option<usize> {
        let lines = self.next_code_lines.get_or_init(|| {
            let mut lines = vec![None; self.line_count + 1];
            let mut next = None;
            for line in (1..=self.line_count).rev() {
                if !self.is_comment_only_line(line) {
                    next = Some(line);
                } else if self.line(line).is_blank() {
                    next = None;
                }
                lines[line] = next;
            }
            lines
        });
        lines.get(line).copied().flatten()
    }

    pub(crate) fn statement_at_line(&self, line: usize) -> Option<Node<'a>> {
        let statements = self.statements.get_or_init(|| {
            let mut statements: FxHashMap<usize, (usize, Node<'a>)> = FxHashMap::default();
            for node in self.root.into_iter().flat_map(Node::each_node) {
                if node.expr().is_some() && !node.is(Kind::Begin) {
                    let last = node.last_line();
                    let longest = statements.entry(node.first_line()).or_insert((last, node));
                    if last > longest.0 {
                        *longest = (last, node);
                    }
                }
            }
            statements
        });
        statements.get(&line).map(|(_, node)| *node)
    }

    #[must_use]
    pub fn comments_of(&self, node: Node<'a>) -> Vec<Comment<'a>> {
        let map = self.associated.get_or_init(|| {
            let mut associate = Associate {
                comments: &self.comments,
                at: 0,
                map: FxHashMap::default(),
            };
            associate.skip_directives();
            if let Some(root) = self.root {
                associate.visit(root);
            }
            associate.map
        });
        map.get(&node.id())
            .map(|list| list.iter().map(|&index| self.comments[index]).collect())
            .unwrap_or_default()
    }
}

struct Associate<'a, 'c> {
    comments: &'c [Comment<'a>],
    at: usize,
    map: FxHashMap<u32, Vec<usize>>,
}

impl<'a> Associate<'a, '_> {
    fn current(&self) -> Option<Comment<'a>> {
        self.comments.get(self.at).copied()
    }

    fn skip_directives(&mut self) {
        for matches in [
            |text: &str| text.starts_with("#!"),
            |text: &str| MAGIC_COMMENT.is_match(text),
            |text: &str| ENCODING.is_match(text),
        ] {
            if self.current().is_some_and(|c| matches(c.text())) {
                self.at += 1;
            }
        }
    }

    fn take(&mut self, node: Node<'a>) {
        self.map.entry(node.id()).or_default().push(self.at);
        self.at += 1;
    }

    fn visit(&mut self, node: Node<'a>) {
        let range = node.range();
        if !node.is(Kind::Begin) {
            while self.current().is_some_and(|c| c.range.end <= range.begin) {
                self.take(node);
            }
        }
        let Some(current) = self.current() else {
            return;
        };
        if current.line() > node.last_line() && !node.is_heredoc() {
            return;
        }
        let mut children: Vec<_> = node.child_nodes().filter(|c| c.expr().is_some()).collect();
        if node.is_any(&[
            Kind::If,
            Kind::While,
            Kind::WhilePost,
            Kind::Until,
            Kind::UntilPost,
            Kind::Masgn,
        ]) {
            children.sort_by_key(|c| c.begin_pos());
        }
        for child in children {
            self.visit(child);
        }
        while self.current().is_some_and(|c| c.range.end <= range.end) {
            self.take(node);
        }
        while self.current().is_some_and(|c| c.line() == node.last_line()) {
            self.take(node);
        }
    }
}
