use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::{mem, slice};

use lib_ruby_parser::nodes;
use lib_ruby_parser::source::CommentType;
use lib_ruby_parser::{
    CheckRegexp, Diagnostic, DiagnosticMessage, Loc, Node as Ast, Parser, ParserOptions,
    ParserResult,
};

use crate::ast::{LocKey as L, NO_PARENT, NodeData, Slot, Tree};
use crate::cops::shared::visibility_help::Visibility;
use crate::encoding;
use crate::kind::Kind as K;
use crate::number;
use crate::prism_error;
use crate::regexp;
use crate::source::{Source, to_u32};
use crate::stack::max_nesting;
use crate::strings::{Dedenter, Mode, Piece, indent_of, pieces, width_after};
use crate::syntax_error::TOO_DEEP;
use crate::tokens::{self, Token};

pub use crate::syntax_error::SyntaxError;

#[derive(Debug)]
pub struct Parsed<'s> {
    pub tree: Tree<'s>,
    pub tokens: Vec<Token>,
    pub comments: Vec<(u32, u32)>,
    pub errors: Vec<SyntaxError>,
}

impl Parsed<'_> {
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }
}

type Span = (u32, u32);

struct Convert<'s> {
    src: &'s Source,
    map: Option<Vec<u32>>,
    nodes: Vec<NodeData>,
    slots: Vec<Slot>,
    locs: Vec<(L, u32, u32)>,
    words: bool,
    heredocs: BTreeSet<(usize, usize)>,
    version: u16,
    inherited_then: Option<Span>,
    error: Option<SyntaxError>,
    nesting: usize,
    max_nesting: usize,
    is_too_deep: bool,
    is_binary: bool,
}

fn run(src: &Source, version: u16, check_regexp: Option<CheckRegexp>) -> ParserResult {
    let options = ParserOptions {
        buffer_name: src.path.clone(),
        record_tokens: true,
        version,
        is_binary: src.is_byte_text(),
        heredocs_like_ruby: src.heredocs_like_ruby,
        check_regexp,
    };
    Parser::new(src.text.as_bytes().to_vec(), options).do_parse()
}

fn regexp_problem(text: &[u8], regexp: &nodes::Regexp, version: u16) -> Option<String> {
    let src = Source::new("", String::from_utf8_lossy(text).into_owned());
    let mut convert = Convert::new(&src, version);
    let parts = convert.parts(&regexp.parts, Some(&regexp.begin_l), Some(&regexp.end_l));
    convert.check_regexp(regexp, &parts);
    convert.error.map(|error| error.message)
}

fn too_deep() -> SyntaxError {
    SyntaxError::new((0, 1), format!("{TOO_DEEP}{} levels deep", max_nesting()))
}

#[must_use]
pub fn parse(src: &Source, version: u16) -> Parsed<'_> {
    let mut result = run(src, version, None);
    let mut convert = Convert::new(src, version);
    let is_accepted = !result.diagnostics.iter().any(|d| d.is_error());
    let mut root = if is_accepted {
        result.ast.as_ref().map(|ast| convert.node(ast))
    } else {
        None
    };
    let mut error = convert.error.take();
    let is_too_deep = convert.is_too_deep;
    if version >= 33 && is_accepted && error.is_none() {
        error = convert.invalid_retry().or_else(|| convert.invalid_child());
    }
    let comments = result
        .comments
        .iter()
        .map(|c| {
            let (begin, end) = convert.span(&c.location);
            let is_inline = c.kind == CommentType::Inline;
            match src.char_before(end as usize) {
                Some('\n') if is_inline => (begin, end - 1),
                Some('\n') => (begin, end),
                _ if is_inline || version >= 33 => (begin, end),
                _ => (begin, end + 2),
            }
        })
        .collect::<Vec<_>>();
    let mut raw = convert.tokens(&result);
    if version < 33 && is_accepted && error.is_none() {
        error = misplaced_label(&raw, version);
    }
    if version < 33 && (error.is_some() || !is_accepted) {
        let recovered = run(src, version, Some(regexp_problem));
        result.is_too_deep |= recovered.is_too_deep;
        if recovered.diagnostics.iter().any(Diagnostic::is_error) {
            error = None;
            raw = convert.tokens(&recovered);
            result.diagnostics = recovered.diagnostics;
        }
        mem::forget(recovered.ast);
    }
    if result.is_too_deep {
        result.diagnostics.clear();
        error = Some(too_deep());
    }
    let tokens = tokens::normalize(src, &raw, &comments, version);
    let last = convert.pos(src.text.len());
    let rejected = result.diagnostics.iter().filter(|d| d.is_error());
    let mut errors: Vec<_> = rejected
        .map(|diagnostic| {
            let span = convert.span(&diagnostic.loc);
            let text = src.text.get(diagnostic.loc.begin..diagnostic.loc.end);
            SyntaxError::from_diagnostic(
                &diagnostic.message,
                text.unwrap_or_default(),
                span,
                &tokens,
                last,
                version,
            )
        })
        .chain(error)
        .map(|error| error.widened(last))
        .collect();
    if version >= 33 {
        prism_error::translate_first(&mut errors, &tokens, src);
    }
    root = root.filter(|_| errors.is_empty());
    let ambiguous = result
        .diagnostics
        .iter()
        .filter(|d| is_ambiguous_prefix(&d.message))
        .map(|d| convert.span(&d.loc))
        .collect();
    if is_too_deep || !errors.is_empty() {
        std::mem::forget(result.ast);
    }
    let mut tree = Tree {
        src,
        nodes: convert.nodes,
        slots: convert.slots,
        locs: convert.locs,
        root,
        ambiguous,
        visibility: Visibility::default(),
    };
    tree.visibility = Visibility::new(tree.root());
    Parsed {
        tree,
        tokens,
        comments,
        errors,
    }
}

fn is_ambiguous_prefix(message: &DiagnosticMessage) -> bool {
    matches!(
        message,
        DiagnosticMessage::AmbiguousRegexp { .. }
            | DiagnosticMessage::AmbiguousFirstArgument { .. }
            | DiagnosticMessage::StarInterpretedAsArgPrefix { .. }
            | DiagnosticMessage::DStarInterpretedAsArgPrefix { .. }
            | DiagnosticMessage::AmpersandInterpretedAsArgPrefix { .. }
    )
}

fn printable(pattern: &str) -> String {
    let mut text = String::with_capacity(pattern.len());
    let mut is_escaped = false;
    for c in pattern.chars() {
        if c == '/' && !is_escaped {
            text.push('\\');
        }
        if c.is_ascii_control() && !c.is_ascii_whitespace() {
            _ = write!(text, "\\x{:02X}", u32::from(c));
        } else {
            text.push(c);
        }
        is_escaped = c == '\\' && !is_escaped;
    }
    text
}

fn misplaced_label(tokens: &[Token], version: u16) -> Option<SyntaxError> {
    tokens.iter().enumerate().find_map(|(index, colon)| {
        let last = index.checked_sub(1)?;
        let word = tokens[last];
        if !matches!(colon.kind, "tCOLON" | "tSYMBEG") || word.end != colon.begin {
            return None;
        }
        let first = if word.kind == "tSTRING_END" && version >= 22 {
            tokens[..last]
                .iter()
                .rposition(|token| token.kind == "tSTRING_BEG")?
        } else if matches!(word.kind, "tIDENTIFIER" | "tCONSTANT" | "tFID")
            || word.kind.starts_with('k')
        {
            last
        } else {
            return None;
        };
        matches!(
            tokens[first.checked_sub(1)?].kind,
            "tEQL"
                | "tOP_ASGN"
                | "tBANG"
                | "tUMINUS"
                | "tUPLUS"
                | "tTILDE"
                | "tDOT2"
                | "tDOT3"
                | "tBDOT2"
                | "tBDOT3"
                | "tCOLON"
                | "tCOLON3"
                | "kIF_MOD"
                | "kUNLESS_MOD"
                | "kWHILE_MOD"
                | "kUNTIL_MOD"
        )
        .then(|| {
            let kind = if word.kind == "tSTRING_END" {
                "tLABEL_END"
            } else {
                "tLABEL"
            };
            SyntaxError::new(
                (word.begin, colon.begin + 1),
                format!("unexpected token {kind}"),
            )
        })
    })
}

impl<'s> Convert<'s> {
    fn tokens(&self, result: &ParserResult) -> Vec<Token> {
        let tokens = result.tokens.iter().map(|token| {
            let (begin, end) = self.span(&token.loc);
            Token {
                kind: token.token_name(),
                begin,
                end,
            }
        });
        tokens.collect()
    }

    fn new(src: &'s Source, version: u16) -> Self {
        let map = (!src.text.is_ascii()).then(|| {
            let mut map = vec![0; src.text.len() + 1];
            let mut index = 0;
            for (at, ch) in src.text.char_indices() {
                for slot in &mut map[at..at + ch.len_utf8()] {
                    *slot = index;
                }
                index += 1;
            }
            map[src.text.len()] = index;
            map
        });
        Convert {
            src,
            map,
            nodes: Vec::new(),
            slots: Vec::new(),
            locs: Vec::new(),
            words: false,
            heredocs: BTreeSet::new(),
            version,
            inherited_then: None,
            error: None,
            nesting: 0,
            max_nesting: max_nesting(),
            is_too_deep: false,
            is_binary: encoding::is_binary(src.raw.as_bytes()),
        }
    }

    fn pos(&self, byte: usize) -> u32 {
        self.map.as_ref().map_or_else(
            || to_u32(byte.min(self.src.text.len())),
            |map| map[byte.min(map.len() - 1)],
        )
    }

    fn span(&self, loc: &Loc) -> Span {
        (self.pos(loc.begin), self.pos(loc.end))
    }

    fn text(&self, loc: &Loc) -> &str {
        self.src.text.get(loc.begin..loc.end).unwrap_or("")
    }

    fn push(
        &mut self,
        kind: K,
        expr: Option<Span>,
        locs: &[(L, Option<Span>)],
        children: Vec<Slot>,
    ) -> Slot {
        let id = to_u32(self.nodes.len());
        let loc_start = to_u32(self.locs.len());
        self.locs.extend(
            locs.iter()
                .filter_map(|&(key, span)| span.map(|(b, e)| (key, b, e))),
        );
        let slot_start = to_u32(self.slots.len());
        for (index, child) in children.iter().enumerate() {
            if let Slot::Node(child) = child {
                let data = &mut self.nodes[*child as usize];
                data.parent = id;
                data.index = to_u32(index);
            }
        }
        let count = to_u32(children.len());
        self.slots.extend(children);
        self.nodes.push(NodeData {
            kind,
            parent: NO_PARENT,
            index: 0,
            children: (slot_start, count),
            locs: (loc_start, to_u32(self.locs.len()) - loc_start),
            expr,
        });
        Slot::Node(id)
    }

    fn invalid_retry(&self) -> Option<SyntaxError> {
        let retry = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.kind == K::Retry)
            .find(|(id, _)| !self.retry_is_valid(*id))?
            .1;
        Some(SyntaxError::new(
            retry.expr?,
            "Invalid retry without rescue",
        ))
    }

    fn invalid_child(&self) -> Option<SyntaxError> {
        self.nodes.iter().find_map(|node| {
            let is_first = node.index == 0 && node.parent != NO_PARENT;
            let parent = self.nodes.get(node.parent as usize).filter(|_| is_first)?;
            let (begin, end) = node.expr?;
            match (node.kind, parent.kind) {
                (K::BlockPass, K::Return | K::Break | K::Next) => Some(SyntaxError::new(
                    (begin, begin + 1),
                    "unexpected '&', expecting end-of-input",
                )),
                (K::Hash, K::Defs) => Some(SyntaxError::new(
                    (begin, end),
                    "cannot define a singleton method for a literal",
                )),
                _ => None,
            }
        })
    }

    fn retry_is_valid(&self, id: usize) -> bool {
        let mut same_scope = true;
        let mut in_definition = false;
        let mut node = &self.nodes[id];
        while node.parent != NO_PARENT {
            let index = node.index;
            node = &self.nodes[node.parent as usize];
            match node.kind {
                K::Defined => return true,
                _ if in_definition => {}
                K::Resbody if same_scope => return true,
                K::Resbody
                | K::Postexe
                | K::Preexe
                | K::Class
                | K::Module
                | K::Sclass
                | K::Def
                | K::Defs => in_definition = true,
                K::Block | K::Numblock | K::Itblock if index > 0 => same_scope = false,
                K::For if index != 1 => same_scope = false,
                K::Ensure if index == 1 => same_scope = false,
                _ => {}
            }
        }
        false
    }

    fn node(&mut self, ast: &Ast) -> u32 {
        match self.convert(ast) {
            Slot::Node(id) => id,
            _ => 0,
        }
    }

    fn opt(&mut self, ast: Option<&Ast>) -> Slot {
        ast.map_or(Slot::None, |ast| self.convert(ast))
    }

    fn all(&mut self, list: &[Ast]) -> Vec<Slot> {
        list.iter().map(|ast| self.convert(ast)).collect()
    }

    fn o(&self, loc: Option<&Loc>) -> Option<Span> {
        loc.map(|loc| self.span(loc))
    }

    fn s(&self, loc: &Loc) -> Option<Span> {
        Some(self.span(loc))
    }

    fn word(&self, loc: &Loc) -> Option<Span> {
        matches!(self.text(loc), "then" | ";" | "do").then(|| self.span(loc))
    }

    fn definition_name(&self, name: &str, loc: &Loc) -> Slot {
        sym(if matches!(name, "!" | "~") {
            self.text(loc)
        } else {
            name
        })
    }

    fn opener(&self, begin: &Loc, after: &Ast) -> Option<Span> {
        self.word(begin).or_else(|| {
            (self.version >= 33)
                .then(|| self.semicolon(after.expression().end))
                .flatten()
        })
    }

    fn semicolon(&self, start: usize) -> Option<Span> {
        let rest = self.src.text.get(start..)?;
        let at = start + rest.len() - rest.trim_ascii_start().len();
        self.src.text[at..]
            .starts_with(';')
            .then(|| (self.pos(at), self.pos(at + 1)))
    }

    fn args(&mut self, args: Option<&Ast>) -> Slot {
        match args {
            Some(args) => self.convert(args),
            None => self.push(K::Args, None, &[], Vec::new()),
        }
    }

    fn leaf(&mut self, kind: K, loc: &Loc) -> Slot {
        self.push(kind, self.s(loc), &[], Vec::new())
    }

    fn keyword(&mut self, kind: K, loc: &Loc) -> Slot {
        let span = self.s(loc);
        self.push(kind, span, &[(L::Keyword, span)], Vec::new())
    }

    fn named(&mut self, kind: K, name: &str, loc: &Loc) -> Slot {
        let span = self.s(loc);
        self.push(kind, span, &[(L::Name, span)], vec![sym(name)])
    }

    fn collection(
        &mut self,
        kind: K,
        list: &[Ast],
        begin: Option<&Loc>,
        end: Option<&Loc>,
        expr: &Loc,
    ) -> Slot {
        let children = self.all(list);
        self.push(
            kind,
            self.s(expr),
            &[(L::Begin, self.o(begin)), (L::End, self.o(end))],
            children,
        )
    }

    fn assign(
        &mut self,
        kind: K,
        name: &str,
        value: Option<&Ast>,
        name_l: &Loc,
        operator: Option<&Loc>,
        expr: &Loc,
    ) -> Slot {
        let mut children = vec![sym(name)];
        if let Some(value) = value {
            children.push(self.convert(value));
        }
        self.push(
            kind,
            self.s(expr),
            &[(L::Name, self.s(name_l)), (L::Operator, self.o(operator))],
            children,
        )
    }

    fn binary(
        &mut self,
        kind: K,
        left: Option<&Ast>,
        right: Option<&Ast>,
        op: &Loc,
        expr: &Loc,
    ) -> Slot {
        let children = vec![self.opt(left), self.opt(right)];
        self.push(kind, self.s(expr), &[(L::Operator, self.s(op))], children)
    }

    fn keyword_args(
        &mut self,
        kind: K,
        args: &[Ast],
        keyword: &Loc,
        begin: Option<&Loc>,
        end: Option<&Loc>,
        expr: &Loc,
    ) -> Slot {
        let children = self.all(args);
        self.push(
            kind,
            self.s(expr),
            &[
                (L::Keyword, self.s(keyword)),
                (L::Begin, self.o(begin)),
                (L::End, self.o(end)),
            ],
            children,
        )
    }

    fn numeric(&mut self, kind: K, value: Slot, expr: &Loc) -> Slot {
        let operator = self
            .text(expr)
            .starts_with(['+', '-'])
            .then(|| (self.pos(expr.begin), self.pos(expr.begin + 1)));
        self.push(kind, self.s(expr), &[(L::Operator, operator)], vec![value])
    }

    fn convert(&mut self, ast: &Ast) -> Slot {
        if self.nesting == self.max_nesting {
            self.is_too_deep = true;
            self.error.get_or_insert_with(too_deep);
            return self.push(K::Nil, None, &[], Vec::new());
        }
        self.nesting += 1;
        let slot = self.convert_shallow(ast);
        self.nesting -= 1;
        slot
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one arm for every node of the parser"
    )]
    fn convert_shallow(&mut self, ast: &Ast) -> Slot {
        match ast {
            Ast::Alias(n) => {
                let children = vec![self.convert(&n.to), self.convert(&n.from)];
                self.push(
                    K::Alias,
                    self.s(&n.expression_l),
                    &[(L::Keyword, self.s(&n.keyword_l))],
                    children,
                )
            }
            Ast::And(n) => self.binary(
                K::And,
                Some(&n.lhs),
                Some(&n.rhs),
                &n.operator_l,
                &n.expression_l,
            ),
            Ast::Or(n) => self.binary(
                K::Or,
                Some(&n.lhs),
                Some(&n.rhs),
                &n.operator_l,
                &n.expression_l,
            ),
            Ast::AndAsgn(n) => self.shorthand(
                K::AndAsgn,
                &n.recv,
                None,
                &n.value,
                &n.operator_l,
                &n.expression_l,
            ),
            Ast::OrAsgn(n) => self.shorthand(
                K::OrAsgn,
                &n.recv,
                None,
                &n.value,
                &n.operator_l,
                &n.expression_l,
            ),
            Ast::OpAsgn(n) => self.shorthand(
                K::OpAsgn,
                &n.recv,
                Some(n.operator.trim_end_matches('=')),
                &n.value,
                &n.operator_l,
                &n.expression_l,
            ),
            Ast::Masgn(n) => self.binary(
                K::Masgn,
                Some(&n.lhs),
                Some(&n.rhs),
                &n.operator_l,
                &n.expression_l,
            ),
            Ast::Arg(n) => self.named(K::Arg, &n.name, &n.expression_l),
            Ast::Shadowarg(n) => self.named(K::Shadowarg, &n.name, &n.expression_l),
            Ast::Args(n) => self.collection(
                K::Args,
                &n.args,
                n.begin_l.as_ref(),
                n.end_l.as_ref(),
                &n.expression_l,
            ),
            Ast::Array(n) => {
                let outer = self.words;
                self.words = n
                    .begin_l
                    .as_ref()
                    .is_some_and(|loc| self.text(loc).starts_with('%'));
                let array = self.collection(
                    K::Array,
                    &n.elements,
                    n.begin_l.as_ref(),
                    n.end_l.as_ref(),
                    &n.expression_l,
                );
                self.words = outer;
                array
            }
            Ast::ArrayPattern(n) => self.collection(
                K::ArrayPattern,
                &n.elements,
                n.begin_l.as_ref(),
                n.end_l.as_ref(),
                &n.expression_l,
            ),
            Ast::ArrayPatternWithTail(n) => self.collection(
                K::ArrayPatternWithTail,
                &n.elements,
                n.begin_l.as_ref(),
                n.end_l.as_ref(),
                &n.expression_l,
            ),
            Ast::FindPattern(n) => self.collection(
                K::FindPattern,
                &n.elements,
                n.begin_l.as_ref(),
                n.end_l.as_ref(),
                &n.expression_l,
            ),
            Ast::HashPattern(n) => self.collection(
                K::HashPattern,
                &n.elements,
                n.begin_l.as_ref(),
                n.end_l.as_ref(),
                &n.expression_l,
            ),
            Ast::ConstPattern(n) => {
                let children = vec![self.convert(&n.const_), self.convert(&n.pattern)];
                self.push(
                    K::ConstPattern,
                    self.s(&n.expression_l),
                    &[(L::Begin, self.s(&n.begin_l)), (L::End, self.s(&n.end_l))],
                    children,
                )
            }
            Ast::BackRef(n) => {
                self.push(K::BackRef, self.s(&n.expression_l), &[], vec![sym(&n.name)])
            }
            Ast::NthRef(n) => self.push(
                K::NthRef,
                self.s(&n.expression_l),
                &[],
                vec![Slot::Int(n.name.as_str().into())],
            ),
            Ast::Begin(n) => self.collection(
                K::Begin,
                &n.statements,
                n.begin_l.as_ref(),
                n.end_l.as_ref(),
                &n.expression_l,
            ),
            Ast::KwBegin(n) => self.collection(
                K::Kwbegin,
                &n.statements,
                n.begin_l.as_ref(),
                n.end_l.as_ref(),
                &n.expression_l,
            ),
            Ast::Block(n) => {
                let children = vec![
                    self.convert(&n.call),
                    self.args(n.args.as_deref()),
                    self.opt(n.body.as_deref()),
                ];
                self.push(
                    K::Block,
                    self.s(&n.expression_l),
                    &[(L::Begin, self.s(&n.begin_l)), (L::End, self.s(&n.end_l))],
                    children,
                )
            }
            Ast::Numblock(n) => {
                let (kind, argument) = if n.numargs == 0 {
                    (K::Itblock, sym("it"))
                } else {
                    (K::Numblock, Slot::Int(n.numargs.to_string().into()))
                };
                let children = vec![self.convert(&n.call), argument, self.convert(&n.body)];
                self.push(
                    kind,
                    self.s(&n.expression_l),
                    &[(L::Begin, self.s(&n.begin_l)), (L::End, self.s(&n.end_l))],
                    children,
                )
            }
            Ast::BlockPass(n) => {
                let value = self.opt(n.value.as_deref());
                self.push(
                    K::BlockPass,
                    self.s(&n.expression_l),
                    &[(L::Operator, self.s(&n.operator_l))],
                    vec![value],
                )
            }
            Ast::Blockarg(n) => {
                let name = n.name.as_deref().map_or(Slot::None, sym);
                self.push(
                    K::Blockarg,
                    self.s(&n.expression_l),
                    &[(L::Name, self.o(n.name_l.as_ref()))],
                    vec![name],
                )
            }
            Ast::Break(n) => {
                self.keyword_args(K::Break, &n.args, &n.keyword_l, None, None, &n.expression_l)
            }
            Ast::Next(n) => {
                self.keyword_args(K::Next, &n.args, &n.keyword_l, None, None, &n.expression_l)
            }
            Ast::Return(n) => self.keyword_args(
                K::Return,
                &n.args,
                &n.keyword_l,
                None,
                None,
                &n.expression_l,
            ),
            Ast::Super(n) => self.keyword_args(
                K::Super,
                &n.args,
                &n.keyword_l,
                n.begin_l.as_ref(),
                n.end_l.as_ref(),
                &n.expression_l,
            ),
            Ast::Yield(n) => self.keyword_args(
                K::Yield,
                &n.args,
                &n.keyword_l,
                n.begin_l.as_ref(),
                n.end_l.as_ref(),
                &n.expression_l,
            ),
            Ast::ZSuper(n) => self.keyword(K::Zsuper, &n.expression_l),
            Ast::Redo(n) => self.keyword(K::Redo, &n.expression_l),
            Ast::Retry(n) => self.keyword(K::Retry, &n.expression_l),
            Ast::Defined(n) => {
                let children = vec![self.convert(&n.value)];
                self.push(
                    K::Defined,
                    self.s(&n.expression_l),
                    &[
                        (L::Keyword, self.s(&n.keyword_l)),
                        (L::Begin, self.o(n.begin_l.as_ref())),
                        (L::End, self.o(n.end_l.as_ref())),
                    ],
                    children,
                )
            }
            Ast::Undef(n) => self.keyword_args(
                K::Undef,
                &n.names,
                &n.keyword_l,
                None,
                None,
                &n.expression_l,
            ),
            Ast::CSend(n) => {
                let recv = self.convert(&n.recv);
                self.call(
                    K::Csend,
                    recv,
                    &n.method_name,
                    &n.args,
                    &[
                        (L::Dot, self.s(&n.dot_l)),
                        (L::Selector, self.o(n.selector_l.as_ref())),
                        (L::Operator, self.o(n.operator_l.as_ref())),
                        (L::Begin, self.o(n.begin_l.as_ref())),
                        (L::End, self.o(n.end_l.as_ref())),
                    ],
                    &n.expression_l,
                )
            }
            Ast::Send(n)
                if n.method_name == "=~"
                    && n.args.len() == 1
                    && n.dot_l.is_none()
                    && matches!(n.recv.as_deref(), Some(Ast::Regexp(re)) if self.is_static_regexp(&re.parts)) =>
            {
                let children = vec![self.opt(n.recv.as_deref()), self.convert(&n.args[0])];
                self.push(
                    K::MatchWithLvasgn,
                    self.s(&n.expression_l),
                    &[(L::Selector, self.o(n.selector_l.as_ref()))],
                    children,
                )
            }
            Ast::Send(n) => {
                let recv = self.opt(n.recv.as_deref());
                self.call(
                    K::Send,
                    recv,
                    &n.method_name,
                    &n.args,
                    &[
                        (L::Dot, self.o(n.dot_l.as_ref())),
                        (L::Selector, self.o(n.selector_l.as_ref())),
                        (L::Operator, self.o(n.operator_l.as_ref())),
                        (L::Begin, self.o(n.begin_l.as_ref())),
                        (L::End, self.o(n.end_l.as_ref())),
                    ],
                    &n.expression_l,
                )
            }
            Ast::Index(n) => {
                let recv = self.convert(&n.recv);
                let selector = Loc {
                    begin: n.begin_l.begin,
                    end: n.end_l.end,
                };
                self.call(
                    K::Send,
                    recv,
                    "[]",
                    &n.indexes,
                    &[(L::Selector, self.s(&selector))],
                    &n.expression_l,
                )
            }
            Ast::IndexAsgn(n) => {
                let recv = self.convert(&n.recv);
                let selector = Loc {
                    begin: n.begin_l.begin,
                    end: n.end_l.end,
                };
                let mut children = vec![recv, sym("[]=")];
                children.extend(self.all(&n.indexes));
                if let Some(value) = &n.value {
                    children.push(self.convert(value));
                }
                self.push(
                    K::Send,
                    self.s(&n.expression_l),
                    &[
                        (L::Selector, self.s(&selector)),
                        (L::Operator, self.o(n.operator_l.as_ref())),
                    ],
                    children,
                )
            }
            Ast::Lambda(n) => {
                let span = self.s(&n.expression_l);
                self.push(
                    K::Send,
                    span,
                    &[(L::Selector, span)],
                    vec![Slot::None, sym("lambda")],
                )
            }
            Ast::Case(n) => {
                let mut children = vec![self.opt(n.expr.as_deref())];
                children.extend(self.all(&n.when_bodies));
                children.push(self.opt(n.else_body.as_deref()));
                self.push(
                    K::Case,
                    self.s(&n.expression_l),
                    &[
                        (L::Keyword, self.s(&n.keyword_l)),
                        (L::Else, self.o(n.else_l.as_ref())),
                        (L::End, self.s(&n.end_l)),
                    ],
                    children,
                )
            }
            Ast::CaseMatch(n) => {
                let mut children = vec![self.convert(&n.expr)];
                children.extend(self.all(&n.in_bodies));
                children.push(self.opt(n.else_body.as_deref()));
                self.push(
                    K::CaseMatch,
                    self.s(&n.expression_l),
                    &[
                        (L::Keyword, self.s(&n.keyword_l)),
                        (L::Else, self.o(n.else_l.as_ref())),
                        (L::End, self.s(&n.end_l)),
                    ],
                    children,
                )
            }
            Ast::When(n) => {
                let opener = n
                    .patterns
                    .last()
                    .and_then(|last| self.opener(&n.begin_l, last));
                let mut children = self.all(&n.patterns);
                children.push(self.opt(n.body.as_deref()));
                self.push(
                    K::When,
                    self.s(&n.expression_l),
                    &[(L::Keyword, self.s(&n.keyword_l)), (L::Begin, opener)],
                    children,
                )
            }
            Ast::InPattern(n) => {
                let opener = self.opener(&n.begin_l, n.guard.as_deref().unwrap_or(&n.pattern));
                let children = vec![
                    self.convert(&n.pattern),
                    self.opt(n.guard.as_deref()),
                    self.opt(n.body.as_deref()),
                ];
                self.push(
                    K::InPattern,
                    self.s(&n.expression_l),
                    &[(L::Keyword, self.s(&n.keyword_l)), (L::Begin, opener)],
                    children,
                )
            }
            Ast::Casgn(n) => {
                let mut children = vec![self.opt(n.scope.as_deref()), sym(&n.name)];
                if let Some(value) = &n.value {
                    children.push(self.convert(value));
                }
                self.push(
                    K::Casgn,
                    self.s(&n.expression_l),
                    &[
                        (L::DoubleColon, self.o(n.double_colon_l.as_ref())),
                        (L::Name, self.s(&n.name_l)),
                        (L::Operator, self.o(n.operator_l.as_ref())),
                    ],
                    children,
                )
            }
            Ast::Const(n) => {
                let children = vec![self.opt(n.scope.as_deref()), sym(&n.name)];
                if self.version < 33
                    && n.scope.is_some()
                    && self.src.text[n.expression_l.end..].starts_with("!=")
                {
                    if matches!(n.scope.as_deref(), Some(Ast::Cbase(_))) {
                        let span = (self.pos(n.name_l.begin), self.pos(n.name_l.end) + 1);
                        self.error
                            .get_or_insert_with(|| SyntaxError::new(span, "unexpected token tFID"));
                    }
                    return self.push(
                        K::Send,
                        self.s(&n.expression_l),
                        &[
                            (L::Dot, self.o(n.double_colon_l.as_ref())),
                            (L::Selector, self.s(&n.name_l)),
                        ],
                        children,
                    );
                }
                self.push(
                    K::Const,
                    self.s(&n.expression_l),
                    &[
                        (L::DoubleColon, self.o(n.double_colon_l.as_ref())),
                        (L::Name, self.s(&n.name_l)),
                    ],
                    children,
                )
            }
            Ast::Cbase(n) => self.leaf(K::Cbase, &n.expression_l),
            Ast::Class(n) => {
                let children = vec![
                    self.convert(&n.name),
                    self.opt(n.superclass.as_deref()),
                    self.opt(n.body.as_deref()),
                ];
                let name = self.child_expr(&children[0]);
                self.push(
                    K::Class,
                    self.s(&n.expression_l),
                    &[
                        (L::Keyword, self.s(&n.keyword_l)),
                        (L::Operator, self.o(n.operator_l.as_ref())),
                        (L::Name, name),
                        (L::End, self.s(&n.end_l)),
                    ],
                    children,
                )
            }
            Ast::Module(n) => {
                let children = vec![self.convert(&n.name), self.opt(n.body.as_deref())];
                let name = self.child_expr(&children[0]);
                self.push(
                    K::Module,
                    self.s(&n.expression_l),
                    &[
                        (L::Keyword, self.s(&n.keyword_l)),
                        (L::Name, name),
                        (L::End, self.s(&n.end_l)),
                    ],
                    children,
                )
            }
            Ast::SClass(n) => {
                let children = vec![self.convert(&n.expr), self.opt(n.body.as_deref())];
                self.push(
                    K::Sclass,
                    self.s(&n.expression_l),
                    &[
                        (L::Keyword, self.s(&n.keyword_l)),
                        (L::Operator, self.s(&n.operator_l)),
                        (L::End, self.s(&n.end_l)),
                    ],
                    children,
                )
            }
            Ast::Def(n) => {
                let children = vec![
                    self.definition_name(&n.name, &n.name_l),
                    self.args(n.args.as_deref()),
                    self.opt(n.body.as_deref()),
                ];
                self.push(
                    K::Def,
                    self.s(&n.expression_l),
                    &[
                        (L::Keyword, self.s(&n.keyword_l)),
                        (L::Name, self.s(&n.name_l)),
                        (L::End, self.o(n.end_l.as_ref())),
                        (L::Assignment, self.o(n.assignment_l.as_ref())),
                    ],
                    children,
                )
            }
            Ast::Defs(n) => {
                let children = vec![
                    self.convert(&n.definee),
                    self.definition_name(&n.name, &n.name_l),
                    self.args(n.args.as_deref()),
                    self.opt(n.body.as_deref()),
                ];
                self.push(
                    K::Defs,
                    self.s(&n.expression_l),
                    &[
                        (L::Keyword, self.s(&n.keyword_l)),
                        (L::Operator, self.s(&n.operator_l)),
                        (L::Name, self.s(&n.name_l)),
                        (L::End, self.o(n.end_l.as_ref())),
                        (L::Assignment, self.o(n.assignment_l.as_ref())),
                    ],
                    children,
                )
            }
            Ast::Cvar(n) => self.named(K::Cvar, &n.name, &n.expression_l),
            Ast::Ivar(n) => self.named(K::Ivar, &n.name, &n.expression_l),
            Ast::Gvar(n) => self.named(K::Gvar, &n.name, &n.expression_l),
            Ast::Lvar(n) => self.named(K::Lvar, &n.name, &n.expression_l),
            Ast::Cvasgn(n) => self.assign(
                K::Cvasgn,
                &n.name,
                n.value.as_deref(),
                &n.name_l,
                n.operator_l.as_ref(),
                &n.expression_l,
            ),
            Ast::Ivasgn(n) => self.assign(
                K::Ivasgn,
                &n.name,
                n.value.as_deref(),
                &n.name_l,
                n.operator_l.as_ref(),
                &n.expression_l,
            ),
            Ast::Gvasgn(n) => self.assign(
                K::Gvasgn,
                &n.name,
                n.value.as_deref(),
                &n.name_l,
                n.operator_l.as_ref(),
                &n.expression_l,
            ),
            Ast::Lvasgn(n) => self.assign(
                K::Lvasgn,
                &n.name,
                n.value.as_deref(),
                &n.name_l,
                n.operator_l.as_ref(),
                &n.expression_l,
            ),
            Ast::Dstr(n) => self.string(
                K::Dstr,
                &n.parts,
                n.begin_l.as_ref(),
                n.end_l.as_ref(),
                &n.expression_l,
            ),
            Ast::Dsym(n) => self.string(
                K::Dsym,
                &n.parts,
                n.begin_l.as_ref(),
                n.end_l.as_ref(),
                &n.expression_l,
            ),
            Ast::Xstr(n) => self.string(
                K::Xstr,
                &n.parts,
                Some(&n.begin_l),
                Some(&n.end_l),
                &n.expression_l,
            ),
            Ast::Heredoc(n) => self.heredoc(
                K::Dstr,
                &n.parts,
                &n.heredoc_body_l,
                &n.heredoc_end_l,
                &n.expression_l,
            ),
            Ast::XHeredoc(n) => self.heredoc(
                K::Xstr,
                &n.parts,
                &n.heredoc_body_l,
                &n.heredoc_end_l,
                &n.expression_l,
            ),
            Ast::Str(n) => self.str(n),
            Ast::Sym(n) => {
                if let (Some(begin), Some(end)) = (&n.begin_l, &n.end_l)
                    && let Some(mode) = self.opening(Some(begin))
                {
                    let split = self.pieces(begin.end, end.begin, mode);
                    if split.len() != 1 {
                        let children = split
                            .into_iter()
                            .map(|piece| self.piece(piece.begin, piece.end, piece.value))
                            .collect();
                        return self.push(
                            K::Dsym,
                            self.s(&n.expression_l),
                            &[(L::Begin, self.s(begin)), (L::End, self.s(end))],
                            children,
                        );
                    }
                }
                let name = String::from_utf8_lossy(n.name.as_raw());
                let name = match (&*name, &n.begin_l) {
                    (operator @ ("!@" | "~@"), Some(begin)) if self.text(begin) == ":" => {
                        &operator[..1]
                    }
                    _ => &name,
                };
                let value = Slot::Sym(name.into());
                self.push(
                    K::Sym,
                    self.s(&n.expression_l),
                    &[
                        (L::Begin, self.o(n.begin_l.as_ref())),
                        (L::End, self.o(n.end_l.as_ref())),
                    ],
                    vec![value],
                )
            }
            Ast::EFlipFlop(n) => self.binary(
                K::Eflipflop,
                n.left.as_deref(),
                n.right.as_deref(),
                &n.operator_l,
                &n.expression_l,
            ),
            Ast::IFlipFlop(n) => self.binary(
                K::Iflipflop,
                n.left.as_deref(),
                n.right.as_deref(),
                &n.operator_l,
                &n.expression_l,
            ),
            Ast::Erange(n) => self.binary(
                K::Erange,
                n.left.as_deref(),
                n.right.as_deref(),
                &n.operator_l,
                &n.expression_l,
            ),
            Ast::Irange(n) => self.binary(
                K::Irange,
                n.left.as_deref(),
                n.right.as_deref(),
                &n.operator_l,
                &n.expression_l,
            ),
            Ast::EmptyElse(n) => self.leaf(K::EmptyElse, &n.expression_l),
            Ast::Encoding(n) => {
                let span = self.s(&n.expression_l);
                let scope = self.push(
                    K::Const,
                    None,
                    &[(L::Name, None)],
                    vec![Slot::None, sym("Encoding")],
                );
                self.push(K::Const, span, &[], vec![scope, sym("UTF_8")])
            }
            Ast::Ensure(n) => {
                let children = vec![self.opt(n.body.as_deref()), self.opt(n.ensure.as_deref())];
                self.push(
                    K::Ensure,
                    self.s(&n.expression_l),
                    &[(L::Keyword, self.s(&n.keyword_l))],
                    children,
                )
            }
            Ast::False(n) => self.leaf(K::False, &n.expression_l),
            Ast::True(n) => self.leaf(K::True, &n.expression_l),
            Ast::Nil(n) => self.leaf(K::Nil, &n.expression_l),
            Ast::Self_(n) => self.leaf(K::Self_, &n.expression_l),
            Ast::ForwardArg(n) => self.leaf(K::ForwardArg, &n.expression_l),
            Ast::ForwardedArgs(n) => self.leaf(K::ForwardedArgs, &n.expression_l),
            Ast::File(n) => {
                let value = Slot::Str(self.src.path.as_bytes().into());
                self.push(K::Str, self.s(&n.expression_l), &[], vec![value])
            }
            Ast::Line(n) => {
                let span = self.span(&n.expression_l);
                let line = self.src.line_of(span.0 as usize);
                self.push(
                    K::Int,
                    Some(span),
                    &[],
                    vec![Slot::Int(line.to_string().into())],
                )
            }
            Ast::Int(n) => {
                self.numeric(K::Int, Slot::Int(n.value.as_str().into()), &n.expression_l)
            }
            Ast::Float(n) => self.numeric(
                K::Float,
                Slot::Float(n.value.as_str().into()),
                &n.expression_l,
            ),
            Ast::Complex(n) => self.numeric(
                K::Complex,
                Slot::Str(number::complex(&n.value).into_bytes().into()),
                &n.expression_l,
            ),
            Ast::Rational(n) => self.numeric(
                K::Rational,
                Slot::Str(number::rational(&n.value).into_bytes().into()),
                &n.expression_l,
            ),
            Ast::For(n) => {
                let children = vec![
                    self.convert(&n.iterator),
                    self.convert(&n.iteratee),
                    self.opt(n.body.as_deref()),
                ];
                let opener = self.opener(&n.begin_l, &n.iteratee);
                self.push(
                    K::For,
                    self.s(&n.expression_l),
                    &[
                        (L::Keyword, self.s(&n.keyword_l)),
                        (L::In, self.s(&n.operator_l)),
                        (L::Begin, opener),
                        (L::End, self.s(&n.end_l)),
                    ],
                    children,
                )
            }
            Ast::Hash(n) => self.collection(
                K::Hash,
                &n.pairs,
                n.begin_l.as_ref(),
                n.end_l.as_ref(),
                &n.expression_l,
            ),
            Ast::Kwargs(n) => self.collection(K::Hash, &n.pairs, None, None, &n.expression_l),
            Ast::If(n) => {
                let inherited = self.inherited_then.take();
                let then = self
                    .word(&n.begin_l)
                    .filter(|_| self.version < 33 || self.text(&n.begin_l) == "then")
                    .or(inherited);
                let opener = then.or_else(|| self.opener(&n.begin_l, &n.cond));
                let cond = self.convert(&n.cond);
                let if_true = self.opt(n.if_true.as_deref());
                if n.else_l
                    .as_ref()
                    .is_some_and(|loc| self.text(loc) == "elsif")
                {
                    self.inherited_then = then.filter(|_| self.version >= 33);
                }
                let children = vec![cond, if_true, self.opt(n.if_false.as_deref())];
                let (begin, whole) = self.span(&n.expression_l);
                let end = if n.end_l.is_some() {
                    whole
                } else {
                    self.child_expr(&children[2])
                        .or_else(|| self.o(n.else_l.as_ref()))
                        .or_else(|| self.child_expr(&children[1]))
                        .or(opener)
                        .or_else(|| self.child_expr(&children[0]))
                        .map_or(whole, |span| span.1)
                };
                let keyword = self.span(&n.keyword_l);
                let begin = opener
                    .filter(|_| end < keyword.1)
                    .map_or(begin, |span| span.0);
                let end = end.max(keyword.1);
                self.push(
                    K::If,
                    Some((begin, end)),
                    &[
                        (L::Keyword, self.s(&n.keyword_l)),
                        (L::Begin, opener),
                        (L::Else, self.o(n.else_l.as_ref())),
                        (L::End, self.o(n.end_l.as_ref())),
                    ],
                    children,
                )
            }
            Ast::IfMod(n) => {
                let children = vec![
                    self.convert(&n.cond),
                    self.opt(n.if_true.as_deref()),
                    self.opt(n.if_false.as_deref()),
                ];
                self.push(
                    K::If,
                    self.s(&n.expression_l),
                    &[(L::Keyword, self.s(&n.keyword_l))],
                    children,
                )
            }
            Ast::IfTernary(n) => {
                let children = vec![
                    self.convert(&n.cond),
                    self.convert(&n.if_true),
                    self.convert(&n.if_false),
                ];
                self.push(
                    K::If,
                    self.s(&n.expression_l),
                    &[
                        (L::Question, self.s(&n.question_l)),
                        (L::Colon, self.s(&n.colon_l)),
                    ],
                    children,
                )
            }
            Ast::IfGuard(n) => {
                let children = vec![self.convert(&n.cond)];
                self.push(
                    K::IfGuard,
                    self.s(&n.expression_l),
                    &[(L::Keyword, self.s(&n.keyword_l))],
                    children,
                )
            }
            Ast::UnlessGuard(n) => {
                let children = vec![self.convert(&n.cond)];
                self.push(
                    K::UnlessGuard,
                    self.s(&n.expression_l),
                    &[(L::Keyword, self.s(&n.keyword_l))],
                    children,
                )
            }
            Ast::Kwarg(n) => self.push(
                K::Kwarg,
                self.s(&n.expression_l),
                &[(L::Name, self.s(&n.name_l))],
                vec![sym(&n.name)],
            ),
            Ast::Kwnilarg(n) => self.push(
                K::Kwnilarg,
                self.s(&n.expression_l),
                &[(L::Name, self.s(&n.name_l))],
                Vec::new(),
            ),
            Ast::Kwoptarg(n) => {
                let children = vec![sym(&n.name), self.convert(&n.default)];
                self.push(
                    K::Kwoptarg,
                    self.s(&n.expression_l),
                    &[(L::Name, self.s(&n.name_l))],
                    children,
                )
            }
            Ast::Kwrestarg(n) => self.star(
                K::Kwrestarg,
                n.name.as_deref(),
                n.name_l.as_ref(),
                &n.expression_l,
            ),
            Ast::Restarg(n) => self.star(
                K::Restarg,
                n.name.as_deref(),
                n.name_l.as_ref(),
                &n.expression_l,
            ),
            Ast::Kwsplat(n) if matches!(*n.value, Ast::ForwardedArgs(_)) => {
                self.leaf(K::ForwardedKwrestarg, &n.expression_l)
            }
            Ast::Kwsplat(n) => {
                let children = vec![self.convert(&n.value)];
                self.push(
                    K::Kwsplat,
                    self.s(&n.expression_l),
                    &[(L::Operator, self.s(&n.operator_l))],
                    children,
                )
            }
            Ast::MatchAlt(n) => self.binary(
                K::MatchAlt,
                Some(&n.lhs),
                Some(&n.rhs),
                &n.operator_l,
                &n.expression_l,
            ),
            Ast::MatchAs(n) => self.binary(
                K::MatchAs,
                Some(&n.value),
                Some(&n.as_),
                &n.operator_l,
                &n.expression_l,
            ),
            Ast::MatchCurrentLine(n) => {
                let children = vec![self.convert(&n.re)];
                self.push(K::MatchCurrentLine, self.s(&n.expression_l), &[], children)
            }
            Ast::MatchNilPattern(n) => self.push(
                K::MatchNilPattern,
                self.s(&n.expression_l),
                &[(L::Name, self.s(&n.name_l))],
                Vec::new(),
            ),
            Ast::MatchPattern(n) => self.binary(
                K::MatchPattern,
                Some(&n.value),
                Some(&n.pattern),
                &n.operator_l,
                &n.expression_l,
            ),
            Ast::MatchPatternP(n) => self.binary(
                K::MatchPatternP,
                Some(&n.value),
                Some(&n.pattern),
                &n.operator_l,
                &n.expression_l,
            ),
            Ast::MatchRest(n) => {
                let mut children = Vec::new();
                if let Some(name) = &n.name {
                    children.push(self.convert(name));
                }
                self.push(
                    K::MatchRest,
                    self.s(&n.expression_l),
                    &[(L::Operator, self.s(&n.operator_l))],
                    children,
                )
            }
            Ast::MatchVar(n) => self.push(
                K::MatchVar,
                self.s(&n.expression_l),
                &[(L::Name, self.s(&n.name_l))],
                vec![sym(&n.name)],
            ),
            Ast::MatchWithLvasgn(n) => {
                let children = vec![self.convert(&n.re), self.convert(&n.value)];
                self.push(
                    K::MatchWithLvasgn,
                    self.s(&n.expression_l),
                    &[(L::Selector, self.s(&n.operator_l))],
                    children,
                )
            }
            Ast::Mlhs(n) => self.collection(
                K::Mlhs,
                &n.items,
                n.begin_l.as_ref(),
                n.end_l.as_ref(),
                &n.expression_l,
            ),
            Ast::Optarg(n) => {
                let children = vec![sym(&n.name), self.convert(&n.default)];
                self.push(
                    K::Optarg,
                    self.s(&n.expression_l),
                    &[
                        (L::Name, self.s(&n.name_l)),
                        (L::Operator, self.s(&n.operator_l)),
                    ],
                    children,
                )
            }
            Ast::Pair(n) => self.binary(
                K::Pair,
                Some(&n.key),
                Some(&n.value),
                &n.operator_l,
                &n.expression_l,
            ),
            Ast::Pin(n) => {
                let children = vec![self.convert(&n.var)];
                self.push(
                    K::Pin,
                    self.s(&n.expression_l),
                    &[(L::Selector, self.s(&n.selector_l))],
                    children,
                )
            }
            Ast::Postexe(n) => {
                let children = vec![self.opt(n.body.as_deref())];
                self.push(
                    K::Postexe,
                    self.s(&n.expression_l),
                    &[
                        (L::Keyword, self.s(&n.keyword_l)),
                        (L::Begin, self.s(&n.begin_l)),
                        (L::End, self.s(&n.end_l)),
                    ],
                    children,
                )
            }
            Ast::Preexe(n) => {
                let children = vec![self.opt(n.body.as_deref())];
                self.push(
                    K::Preexe,
                    self.s(&n.expression_l),
                    &[
                        (L::Keyword, self.s(&n.keyword_l)),
                        (L::Begin, self.s(&n.begin_l)),
                        (L::End, self.s(&n.end_l)),
                    ],
                    children,
                )
            }
            Ast::Procarg0(n) => self.procarg0(n),
            Ast::RegOpt(n) => {
                let mut options: Vec<char> =
                    n.options.as_deref().unwrap_or_default().chars().collect();
                options.sort_unstable();
                options.dedup();
                let children = options.iter().map(|c| sym(&c.to_string())).collect();
                self.push(K::Regopt, self.s(&n.expression_l), &[], children)
            }
            Ast::Regexp(n) => {
                let mut children = self.parts(&n.parts, Some(&n.begin_l), Some(&n.end_l));
                self.check_regexp(n, &children);
                if let Some(options) = &n.options {
                    children.push(self.convert(options));
                } else {
                    let end = self.span(&n.end_l).1;
                    children.push(self.push(K::Regopt, Some((end, end)), &[], Vec::new()));
                }
                self.push(
                    K::Regexp,
                    self.s(&n.expression_l),
                    &[(L::Begin, self.s(&n.begin_l)), (L::End, self.s(&n.end_l))],
                    children,
                )
            }
            Ast::Rescue(n) => {
                let mut children = vec![self.opt(n.body.as_deref())];
                children.extend(self.all(&n.rescue_bodies));
                let last = children.last().and_then(|slot| self.child_expr(slot));
                children.push(self.opt(n.else_.as_deref()));
                let end = if n.else_l.is_some() {
                    self.child_expr(&children[children.len() - 1])
                        .or_else(|| self.o(n.else_l.as_ref()))
                } else {
                    last
                };
                let (begin, whole) = self.span(&n.expression_l);
                self.push(
                    K::Rescue,
                    Some((begin, end.map_or(whole, |span| span.1))),
                    &[(L::Else, self.o(n.else_l.as_ref()))],
                    children,
                )
            }
            Ast::RescueBody(n) => {
                let children = vec![
                    self.opt(n.exc_list.as_deref()),
                    self.opt(n.exc_var.as_deref()),
                    self.opt(n.body.as_deref()),
                ];
                let begin = if self.version < 33 || n.begin_l.is_none() {
                    n.begin_l.as_ref().and_then(|loc| self.word(loc))
                } else {
                    let after = n.exc_var.as_deref().or(match n.exc_list.as_deref() {
                        Some(Ast::Array(list)) => list.elements.last(),
                        other => other,
                    });
                    self.semicolon(after.map_or(n.keyword_l.end, |last| last.expression().end))
                };
                let keyword = self.span(&n.keyword_l);
                let end = self
                    .child_expr(&children[2])
                    .or(begin)
                    .or_else(|| self.child_expr(&children[1]))
                    .or_else(|| self.child_expr(&children[0]))
                    .unwrap_or(keyword);
                self.push(
                    K::Resbody,
                    Some((keyword.0, end.1)),
                    &[
                        (L::Keyword, self.s(&n.keyword_l)),
                        (L::Assoc, self.o(n.assoc_l.as_ref())),
                        (L::Begin, begin),
                    ],
                    children,
                )
            }
            Ast::Splat(n) if matches!(n.value.as_deref(), Some(Ast::ForwardedArgs(_))) => {
                self.leaf(K::ForwardedRestarg, &n.expression_l)
            }
            Ast::Splat(n) => {
                let mut children = Vec::new();
                if let Some(value) = &n.value {
                    children.push(self.convert(value));
                }
                self.push(
                    K::Splat,
                    self.s(&n.expression_l),
                    &[(L::Operator, self.s(&n.operator_l))],
                    children,
                )
            }
            Ast::Until(n) => self.looped(
                K::Until,
                &n.cond,
                n.body.as_deref(),
                &n.keyword_l,
                n.begin_l.as_ref(),
                n.end_l.as_ref(),
                &n.expression_l,
            ),
            Ast::While(n) => self.looped(
                K::While,
                &n.cond,
                n.body.as_deref(),
                &n.keyword_l,
                n.begin_l.as_ref(),
                n.end_l.as_ref(),
                &n.expression_l,
            ),
            Ast::UntilPost(n) => self.looped(
                K::UntilPost,
                &n.cond,
                Some(&n.body),
                &n.keyword_l,
                None,
                None,
                &n.expression_l,
            ),
            Ast::WhilePost(n) => self.looped(
                K::WhilePost,
                &n.cond,
                Some(&n.body),
                &n.keyword_l,
                None,
                None,
                &n.expression_l,
            ),
        }
    }

    fn shorthand(
        &mut self,
        kind: K,
        target: &Ast,
        operator: Option<&str>,
        value: &Ast,
        operator_l: &Loc,
        expr: &Loc,
    ) -> Slot {
        let target = self.target(target);
        let mut locs = Vec::new();
        if let Slot::Node(id) = target {
            let (start, count) = self.nodes[id as usize].locs;
            locs.extend(
                self.locs[start as usize..(start + count) as usize]
                    .iter()
                    .filter(|entry| entry.0 != L::Operator)
                    .map(|&(key, begin, end)| (key, Some((begin, end)))),
            );
        }
        locs.push((L::Operator, self.s(operator_l)));
        let mut children = vec![target];
        children.extend(operator.map(sym));
        children.push(self.convert(value));
        self.push(kind, self.s(expr), &locs, children)
    }

    fn target(&mut self, target: &Ast) -> Slot {
        let slot = self.convert(target);
        if let (Ast::IndexAsgn(_), Slot::Node(id)) = (target, &slot) {
            let name = self.nodes[*id as usize].children.0 as usize + 1;
            self.slots[name] = sym("[]");
        }
        slot
    }

    fn child_expr(&self, slot: &Slot) -> Option<Span> {
        match slot {
            Slot::Node(id) => self.nodes[*id as usize].expr,
            _ => None,
        }
    }

    fn procarg0(&mut self, n: &nodes::Procarg0) -> Slot {
        if n.args.len() == 1 && n.begin_l.is_none() {
            return self.convert(&n.args[0]);
        }
        self.collection(
            K::Mlhs,
            &n.args,
            n.begin_l.as_ref(),
            n.end_l.as_ref(),
            &n.expression_l,
        )
    }

    fn call(
        &mut self,
        kind: K,
        recv: Slot,
        name: &str,
        args: &[Ast],
        locs: &[(L, Option<Span>)],
        expr: &Loc,
    ) -> Slot {
        let mut children = vec![recv, sym(name)];
        children.extend(self.all(args));
        self.push(kind, self.s(expr), locs, children)
    }

    fn star(&mut self, kind: K, name: Option<&str>, name_l: Option<&Loc>, expr: &Loc) -> Slot {
        let children = name.map(sym).into_iter().collect();
        self.push(kind, self.s(expr), &[(L::Name, self.o(name_l))], children)
    }

    #[expect(clippy::too_many_arguments, reason = "the ranges of a loop")]
    fn looped(
        &mut self,
        kind: K,
        cond: &Ast,
        body: Option<&Ast>,
        keyword: &Loc,
        begin: Option<&Loc>,
        end: Option<&Loc>,
        expr: &Loc,
    ) -> Slot {
        let begin = begin.and_then(|loc| self.opener(loc, cond));
        let children = vec![self.convert(cond), self.opt(body)];
        self.push(
            kind,
            self.s(expr),
            &[
                (L::Keyword, self.s(keyword)),
                (L::Begin, begin),
                (L::End, self.o(end)),
            ],
            children,
        )
    }

    fn opening(&self, begin: Option<&Loc>) -> Option<Mode> {
        begin
            .filter(|_| !self.words)
            .map(|loc| Mode::from_opening(self.text(loc), self.version))
    }

    fn pieces(&self, begin: usize, end: usize, mode: Mode) -> Vec<Piece> {
        let Some(bytes) = self.src.binary() else {
            return pieces(self.src.text.as_bytes(), begin, end, mode);
        };
        let mut pieces = pieces(
            bytes,
            self.pos(begin) as usize,
            self.pos(end) as usize,
            mode,
        );
        for piece in &mut pieces {
            piece.begin = self.src.byte(piece.begin);
            piece.end = self.src.byte(piece.end);
        }
        pieces
    }

    fn bytes(&self, value: &[u8]) -> Vec<u8> {
        match std::str::from_utf8(value) {
            Ok(text) if self.src.binary().is_some() && text.chars().all(|c| c <= '\u{ff}') => {
                text.chars().map(|c| c as u8).collect()
            }
            _ => value.to_vec(),
        }
    }

    fn split(&mut self, begin: usize, end: usize, mode: Mode) -> Vec<Slot> {
        self.pieces(begin, end, mode)
            .into_iter()
            .filter(|piece| self.version < 33 || !piece.value.is_empty())
            .collect::<Vec<_>>()
            .into_iter()
            .map(|piece| self.piece(piece.begin, piece.end, piece.value))
            .collect()
    }

    fn piece(&mut self, begin: usize, end: usize, value: Vec<u8>) -> Slot {
        let span = (self.pos(begin), self.pos(end));
        self.push(K::Str, Some(span), &[], vec![Slot::Str(value.into())])
    }

    fn str(&mut self, n: &nodes::Str) -> Slot {
        let locs = [
            (L::Begin, self.o(n.begin_l.as_ref())),
            (L::End, self.o(n.end_l.as_ref())),
        ];
        let expr = self.s(&n.expression_l);
        let whole = |this: &mut Self| {
            let value = Slot::Str(this.bytes(n.value.as_raw()).into());
            this.push(K::Str, expr, &locs, vec![value])
        };
        let (Some(begin), Some(end)) = (&n.begin_l, &n.end_l) else {
            return whole(self);
        };
        let Some(mode) = self.opening(Some(begin)) else {
            return whole(self);
        };
        if begin.end == end.begin && self.text(begin).starts_with('%') {
            return self.push(K::Dstr, expr, &locs, Vec::new());
        }
        let mut runs = Vec::new();
        self.gap(begin.end, end.begin, &mut runs);
        let parts: Vec<_> = runs
            .into_iter()
            .flatten()
            .flat_map(|(begin, end)| self.pieces(begin, end, mode))
            .collect();
        if let [piece] = &parts[..]
            && (self.version < 33
                || !piece.value.is_empty()
                || !self.text(&n.expression_l).contains('\n'))
        {
            let value = Slot::Str(piece.value.as_slice().into());
            return self.push(K::Str, expr, &locs, vec![value]);
        }
        if parts.is_empty() {
            return whole(self);
        }
        if parts.iter().all(|piece| piece.value.is_empty()) {
            return self.push(K::Dstr, expr, &locs, Vec::new());
        }
        let parts = parts
            .into_iter()
            .map(|piece| self.piece(piece.begin, piece.end, piece.value))
            .collect();
        self.push(K::Dstr, expr, &locs, parts)
    }

    fn string(
        &mut self,
        kind: K,
        parts: &[Ast],
        begin: Option<&Loc>,
        end: Option<&Loc>,
        expr: &Loc,
    ) -> Slot {
        let locs = [(L::Begin, self.o(begin)), (L::End, self.o(end))];
        let children = self.parts(parts, begin, end);
        if kind == K::Dstr
            && begin.is_some()
            && let Some(str) = self.collapse(&children, self.s(expr), &locs)
        {
            return str;
        }
        self.push(kind, self.s(expr), &locs, children)
    }

    fn parts(&mut self, parts: &[Ast], begin: Option<&Loc>, end: Option<&Loc>) -> Vec<Slot> {
        let (Some(mode), Some(begin), Some(end)) = (self.opening(begin), begin, end) else {
            return self.all(parts);
        };
        let mut out = Vec::new();
        for run in self.content(begin.end, end.begin, parts, false) {
            match run {
                Ok((begin, end)) => out.extend(self.split(begin, end, mode)),
                Err(other) => out.push(other),
            }
        }
        out
    }

    fn is_static_regexp(&self, parts: &[Ast]) -> bool {
        parts.iter().all(|part| match part {
            Ast::Str(_) => true,
            Ast::Begin(n) => self.version < 33 && self.is_static_regexp(&n.statements),
            _ => false,
        })
    }

    fn push_static_string(&self, parts: &[Slot], out: &mut Vec<u8>) -> bool {
        parts.iter().all(|part| {
            let Slot::Node(id) = part else { return false };
            let node = &self.nodes[*id as usize];
            let (start, count) = node.children;
            let children = &self.slots[start as usize..][..count as usize];
            match (node.kind, children) {
                (K::Str, [Slot::Str(value)]) => {
                    out.extend_from_slice(value);
                    true
                }
                (K::Begin, _) => self.push_static_string(children, out),
                _ => false,
            }
        })
    }

    fn check_regexp(&mut self, n: &nodes::Regexp, parts: &[Slot]) {
        let mut pattern = Vec::new();
        let is_static = self.push_static_string(parts, &mut pattern);
        let options = match n.options.as_deref() {
            Some(Ast::RegOpt(options)) => options.options.as_deref().unwrap_or_default(),
            _ => "",
        };
        let is_binary = self.is_binary || (self.version >= 33 && options.contains('n'));
        let checked = match str::from_utf8(&pattern) {
            _ if !is_static && (is_binary || self.version < 33) => Ok(()),
            _ if !is_static => parts.iter().try_for_each(|part| {
                let mut bytes = Vec::new();
                self.push_static_string(slice::from_ref(part), &mut bytes);
                str::from_utf8(&bytes).map_or(Ok(()), |part| regexp::check_part(part, options))
            }),
            Ok(pattern) => regexp::check(pattern, options, self.is_binary, self.version),
            Err(_) if is_binary => Ok(()),
            Err(_) => Err("invalid multibyte character".into()),
        };
        if let Err(message) = checked
            && self.error.is_none()
        {
            let source = printable(&String::from_utf8_lossy(&pattern));
            let extended = if options.contains('x') { "x" } else { "" };
            let end = if self.version < 33 {
                n.expression_l.end - options.len()
            } else {
                n.expression_l.end
            };
            self.error = Some(SyntaxError::new(
                (self.pos(n.expression_l.begin), self.pos(end)),
                format!("{message}: /{source}/{extended}"),
            ));
        }
    }

    fn collapse(
        &mut self,
        children: &[Slot],
        expr: Option<Span>,
        locs: &[(L, Option<Span>)],
    ) -> Option<Slot> {
        let [Slot::Node(id)] = children[..] else {
            return None;
        };
        if self.nodes[id as usize].kind != K::Str {
            return None;
        }
        let value = self.slots[self.nodes[id as usize].children.0 as usize].clone();
        Some(self.push(K::Str, expr, locs, vec![value]))
    }

    fn content(
        &mut self,
        begin: usize,
        end: usize,
        parts: &[Ast],
        rereads_heredocs: bool,
    ) -> Vec<Result<(usize, usize), Slot>> {
        let mut out = Vec::new();
        let mut at = begin;
        for part in parts {
            if matches!(part, Ast::Str(_)) {
                continue;
            }
            let span = part.expression();
            let bare = matches!(
                part,
                Ast::Ivar(_) | Ast::Gvar(_) | Ast::Cvar(_) | Ast::BackRef(_) | Ast::NthRef(_)
            );
            let slot = if rereads_heredocs {
                let heredocs = mem::take(&mut self.heredocs);
                let slot = self.convert(part);
                self.heredocs = heredocs;
                slot
            } else {
                self.convert(part)
            };
            self.gap(at, span.begin - usize::from(bare), &mut out);
            out.push(Err(slot));
            at = span.end;
        }
        self.gap(at, end, &mut out);
        out
    }

    fn gap(&self, begin: usize, end: usize, out: &mut Vec<Result<(usize, usize), Slot>>) {
        let mut at = begin;
        while at < end {
            let hole = self.heredocs.range((at, 0)..(end, 0)).next();
            let stop = hole.map_or(end, |hole| hole.0);
            if stop > at {
                out.push(Ok((at, stop)));
            }
            at = hole.map_or(end, |hole| hole.1);
        }
    }

    fn heredoc(&mut self, kind: K, parts: &[Ast], body: &Loc, end: &Loc, expr: &Loc) -> Slot {
        let mut begin = body.begin;
        while let Some(before) = self.heredocs.range((begin, 0)..(begin + 1, 0)).next() {
            begin = before.1;
        }
        let body = Loc {
            begin: begin.min(end.begin),
            end: end.begin,
        };
        let mode = Mode::from_opening(self.text(expr), self.version);
        let by_lines = mode.squiggly && mode.interpolate && self.version >= 33;
        let mut body_begin = body.begin;
        let mut children = Vec::new();
        let like_ruby = self.src.heredocs_like_ruby;
        let rereads = self.version < 33 && !like_ruby;
        let runs = self.content(body.begin, body.end, parts, rereads);
        let level = match (mode.squiggly, like_ruby) {
            (false, _) => 0,
            (true, false) => self.dedent_level(parts, &body, mode),
            (true, true) => self.level_in_ruby(&runs, mode),
        };
        let mut dedenter = Dedenter {
            level,
            at_line_begin: true,
            like_ruby,
        };
        for run in runs {
            let (begin, end) = match run {
                Ok(span) => span,
                Err(part) => {
                    dedenter.at_line_begin = false;
                    children.push(part);
                    continue;
                }
            };
            if by_lines {
                self.dedented_lines(begin, end, &mut dedenter, &mut children, &mut body_begin);
                continue;
            }
            for piece in self.pieces(begin, end, mode) {
                let value = if mode.squiggly {
                    let value = dedenter.dedent(&piece.value);
                    if value.is_empty() {
                        continue;
                    }
                    value
                } else {
                    piece.value
                };
                if value.is_empty() && self.version >= 33 {
                    if children.is_empty() {
                        body_begin = piece.end;
                    }
                    continue;
                }
                children.push(self.piece(piece.begin, piece.end, value));
            }
        }
        self.heredocs.insert((body.begin, end.end + 1));
        let body = Loc {
            begin: if like_ruby { body.begin } else { body_begin },
            end: body.end,
        };
        let locs = [
            (L::HeredocBody, self.s(&body)),
            (L::HeredocEnd, self.s(end)),
        ];
        if kind == K::Dstr
            && let Some(str) = self.collapse(&children, self.s(expr), &locs)
        {
            return str;
        }
        self.push(kind, self.s(expr), &locs, children)
    }

    fn dedented_lines(
        &mut self,
        begin: usize,
        end: usize,
        dedenter: &mut Dedenter,
        children: &mut Vec<Slot>,
        body_begin: &mut usize,
    ) {
        let mode = Mode {
            squiggly: false,
            ..Mode::from_opening("<<~", self.version)
        };
        let mut previous: Option<Piece> = None;
        let mut at = begin;
        while at < end {
            let text = &self.src.text.as_bytes()[at..end];
            let stop = text
                .iter()
                .position(|&b| b == b'\n')
                .map_or(end, |i| at + i + 1);
            let value = self
                .pieces(at, stop, mode)
                .into_iter()
                .flat_map(|piece| piece.value)
                .collect::<Vec<_>>();
            let value = dedenter.dedent(&value);
            dedenter.at_line_begin = true;
            if value.is_empty() {
                if children.is_empty() && previous.is_none() && text[..stop - at].ends_with(b"\\\n")
                {
                    *body_begin = stop;
                }
            } else if let Some(piece) = &mut previous
                && !piece.value.ends_with(b"\n")
            {
                piece.end = stop;
                piece.value.extend(value);
            } else {
                let piece = Piece {
                    begin: at,
                    end: stop,
                    value,
                };
                if let Some(piece) = previous.replace(piece) {
                    children.push(self.piece(piece.begin, piece.end, piece.value));
                }
            }
            at = stop;
        }
        if let Some(piece) = previous {
            children.push(self.piece(piece.begin, piece.end, piece.value));
        }
    }

    fn level_in_ruby(&self, runs: &[Result<(usize, usize), Slot>], mode: Mode) -> usize {
        let text = self.src.text.as_bytes();
        let mut level = usize::MAX;
        let mut starts_a_line = true;
        for (index, run) in runs.iter().enumerate() {
            let Ok((begin, end)) = *run else {
                level = if starts_a_line { 0 } else { level };
                starts_a_line = false;
                continue;
            };
            let is_before_code = matches!(runs.get(index + 1), Some(Err(_)));
            for line in text[begin..end].split_inclusive(|&byte| byte == b'\n') {
                let is_last = is_before_code && !line.ends_with(b"\n");
                if starts_a_line {
                    let found = indent_of(line).or_else(|| is_last.then(|| width_after(0, line)));
                    level = level.min(found.unwrap_or(level));
                }
                starts_a_line = line.ends_with(b"\n") && !(mode.interpolate && continues(line));
            }
        }
        level
    }

    fn dedent_level(&self, parts: &[Ast], body: &Loc, mode: Mode) -> usize {
        let text = self.src.text.as_bytes();
        let mut level: Option<usize> = None;
        let mut at = body.begin;
        let mut parts = parts
            .iter()
            .filter(|part| !matches!(part, Ast::Str(_)))
            .map(Ast::expression)
            .peekable();
        while at < body.end {
            let stop = text[at..body.end]
                .iter()
                .position(|&b| b == b'\n')
                .map_or(body.end, |i| at + i);
            while parts.next_if(|part| part.end <= at).is_some() {}
            let inside = parts.peek().is_some_and(|part| part.begin < at);
            let continued = self.version < 33
                && mode.interpolate
                && at > body.begin
                && continues(&text[body.begin..at]);
            if !inside
                && !continued
                && let Some(found) = indent_of(&text[at..stop])
            {
                level = Some(level.map_or(found, |l| l.min(found)));
            }
            at = stop + 1;
        }
        level.unwrap_or(0)
    }
}

fn continues(before: &[u8]) -> bool {
    let line = before.strip_suffix(b"\n").unwrap_or(before);
    line.iter().rev().take_while(|&&b| b == b'\\').count() % 2 == 1
}

fn sym(name: &str) -> Slot {
    Slot::Sym(name.into())
}
