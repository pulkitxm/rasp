/*! Unwrapped and annotated lines, ported from `clang/lib/Format/UnwrappedLineParser.h` and
`clang/lib/Format/TokenAnnotator.h` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use rustc_hash::FxHashMap;

use crate::budget;
use crate::kinds::{Kind, TT};
use crate::token::{Arenas, OptTok, Sequence, Tok, same_tok};

pub type Line<'a> = &'a AnnotatedLine<'a>;

#[derive(Clone, Default)]
pub struct UnwrappedLine<'a> {
    pub tokens: Vec<UnwrappedLineNode<'a>>,
    pub level: u32,
    pub pp_level: u32,
    pub in_pp_directive: bool,
    pub in_pragma_directive: bool,
    pub in_macro_body: bool,
    pub unbraced_body_level: u32,
    pub must_be_declaration: bool,
    pub seen_decltype_auto: bool,
    pub is_continuation: bool,
    pub is_module_or_import_decl: bool,
    pub matching_opening_block_line_index: Option<usize>,
    pub matching_closing_block_line_index: Option<usize>,
    pub first_start_column: u32,
}

#[derive(Clone)]
pub struct UnwrappedLineNode<'a> {
    pub tok: Tok<'a>,
    pub children: Vec<UnwrappedLine<'a>>,
}

impl UnwrappedLine<'_> {
    fn first_token_address(&self) -> Option<usize> {
        let first = self.tokens.first()?;
        Some(std::ptr::from_ref(first.tok).addr())
    }

    fn same(&self, other: &Self) -> bool {
        self.level == other.level
            && self.pp_level == other.pp_level
            && self.in_pp_directive == other.in_pp_directive
            && self.in_pragma_directive == other.in_pragma_directive
            && self.in_macro_body == other.in_macro_body
            && self.unbraced_body_level == other.unbraced_body_level
            && self.must_be_declaration == other.must_be_declaration
            && self.seen_decltype_auto == other.seen_decltype_auto
            && self.is_continuation == other.is_continuation
            && self.is_module_or_import_decl == other.is_module_or_import_decl
            && self.matching_opening_block_line_index == other.matching_opening_block_line_index
            && self.matching_closing_block_line_index == other.matching_closing_block_line_index
            && self.first_start_column == other.first_start_column
            && self.tokens.len() == other.tokens.len()
            && self.tokens.iter().zip(&other.tokens).all(|(left, right)| {
                std::ptr::eq(left.tok, right.tok)
                    && left.children.len() == right.children.len()
                    && left
                        .children
                        .iter()
                        .zip(&right.children)
                        .all(|(left, right)| left.same(right))
            })
    }
}

pub struct RunLine<'a> {
    line: Rc<UnwrappedLine<'a>>,
    opening: Option<usize>,
    closing: Option<usize>,
}

impl<'a> RunLine<'a> {
    pub fn unwrapped(&self) -> &UnwrappedLine<'a> {
        &self.line
    }

    pub fn annotated(&self, arenas: &'a Arenas<'a>) -> Line<'a> {
        let line = AnnotatedLine::new(arenas, &self.line);
        line.matching_opening_block_line_index.set(self.opening);
        line.matching_closing_block_line_index.set(self.closing);
        line
    }

    pub fn first_token_address(&self) -> Option<usize> {
        self.line.first_token_address()
    }

    pub fn shape(&self) -> usize {
        Rc::as_ptr(&self.line).addr()
    }

    pub fn kept(&self, only_finished: bool) -> Option<Line<'a>> {
        let mut previous: Option<Tok<'a>> = None;
        for node in &self.line.tokens {
            let is_linked = same_tok(node.tok.previous.get(), previous)
                && previous.is_none_or(|previous| same_tok(previous.next.get(), Some(node.tok)));
            if !is_linked || only_finished && !node.tok.finalized.get() {
                return None;
            }
            previous = Some(node.tok);
        }
        if previous?.next.get().is_some() {
            return None;
        }
        let line = self.line.tokens.first()?.tok.line.get()?;
        line.level.set(self.line.level);
        line.matching_opening_block_line_index.set(self.opening);
        line.matching_closing_block_line_index.set(self.closing);
        Some(line)
    }
}

#[derive(Default)]
pub struct SharedLines<'a> {
    known: FxHashMap<usize, Rc<UnwrappedLine<'a>>>,
}

impl<'a> SharedLines<'a> {
    pub fn share(&mut self, lines: Vec<UnwrappedLine<'a>>) -> Vec<RunLine<'a>> {
        budget::reserve(lines.len() * size_of::<RunLine<'_>>());
        lines
            .into_iter()
            .map(|mut line| {
                let opening = line.matching_opening_block_line_index.take();
                let closing = line.matching_closing_block_line_index.take();
                let first = line.first_token_address().unwrap_or_default();
                let line = match self.known.get(&first) {
                    Some(known) if known.same(&line) => Rc::clone(known),
                    _ => {
                        let line = Rc::new(line);
                        self.known.insert(first, Rc::clone(&line));
                        line
                    }
                };
                RunLine {
                    line,
                    opening,
                    closing,
                }
            })
            .collect()
    }
}

impl<'a> UnwrappedLineNode<'a> {
    pub const fn new(tok: Tok<'a>) -> Self {
        Self {
            tok,
            children: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineType {
    Invalid,
    AccessModifier,
    ImportStatement,
    ObjCDecl,
    ObjCMethodDecl,
    ObjCProperty,
    Other,
    PreprocessorDirective,
    VirtualFunctionDecl,
    ArrayOfStructInitializer,
    CommentAbovePPDirective,
    RequiresExpression,
    SimpleRequirement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScopeType {
    Class,
    Enum,
    CompoundRequirement,
    Other,
}

pub struct AnnotatedLine<'a> {
    pub first: Tok<'a>,
    pub last: Cell<Tok<'a>>,
    pub children: RefCell<Vec<Line<'a>>>,
    pub line_type: Cell<LineType>,
    pub level: Cell<u32>,
    pub pp_level: Cell<u32>,
    pub matching_opening_block_line_index: Cell<Option<usize>>,
    pub matching_closing_block_line_index: Cell<Option<usize>>,
    pub in_pp_directive: Cell<bool>,
    pub in_pragma_directive: Cell<bool>,
    pub in_macro_body: Cell<bool>,
    pub is_module_or_import_decl: Cell<bool>,
    pub must_be_declaration: Cell<bool>,
    pub might_be_function_decl: Cell<bool>,
    pub is_multi_variable_decl_stmt: Cell<bool>,
    pub contains_macro_call: Cell<bool>,
    pub computed: Cell<bool>,
    pub affected: Cell<bool>,
    pub leading_empty_lines_affected: Cell<bool>,
    pub children_affected: Cell<bool>,
    pub return_type_wrapped: Cell<bool>,
    pub is_continuation: Cell<bool>,
    pub first_start_column: Cell<u32>,
}

impl<'a> AnnotatedLine<'a> {
    fn blank(first: Tok<'a>) -> Self {
        Self {
            first,
            last: Cell::new(first),
            children: RefCell::default(),
            line_type: Cell::new(LineType::Other),
            level: Cell::default(),
            pp_level: Cell::default(),
            matching_opening_block_line_index: Cell::default(),
            matching_closing_block_line_index: Cell::default(),
            in_pp_directive: Cell::default(),
            in_pragma_directive: Cell::default(),
            in_macro_body: Cell::default(),
            is_module_or_import_decl: Cell::default(),
            must_be_declaration: Cell::default(),
            might_be_function_decl: Cell::default(),
            is_multi_variable_decl_stmt: Cell::default(),
            contains_macro_call: Cell::default(),
            computed: Cell::default(),
            affected: Cell::default(),
            leading_empty_lines_affected: Cell::default(),
            children_affected: Cell::default(),
            return_type_wrapped: Cell::default(),
            is_continuation: Cell::default(),
            first_start_column: Cell::default(),
        }
    }

    pub fn new(arenas: &'a Arenas<'a>, line: &UnwrappedLine<'a>) -> Line<'a> {
        let mut nodes = line.tokens.iter();
        let first_node = nodes.next();
        let first = first_node.map_or_else(|| arenas.new_token(), |node| node.tok);
        let annotated: Line<'a> = first.line.get().unwrap_or_else(|| {
            let fresh = arenas.lines.alloc(Self::blank(first));
            first.line.set(Some(fresh));
            fresh
        });
        annotated.children.borrow_mut().clear();
        annotated.line_type.set(LineType::Other);
        annotated.level.set(line.level);
        annotated.pp_level.set(line.pp_level);
        annotated
            .matching_opening_block_line_index
            .set(line.matching_opening_block_line_index);
        annotated
            .matching_closing_block_line_index
            .set(line.matching_closing_block_line_index);
        annotated.in_pp_directive.set(line.in_pp_directive);
        annotated.in_pragma_directive.set(line.in_pragma_directive);
        annotated.in_macro_body.set(line.in_macro_body);
        annotated
            .is_module_or_import_decl
            .set(line.is_module_or_import_decl);
        annotated.must_be_declaration.set(line.must_be_declaration);
        annotated.might_be_function_decl.set(false);
        annotated.is_multi_variable_decl_stmt.set(false);
        annotated.contains_macro_call.set(false);
        annotated.computed.set(false);
        annotated.affected.set(true);
        annotated.leading_empty_lines_affected.set(true);
        annotated.children_affected.set(!line.in_pp_directive);
        annotated.return_type_wrapped.set(false);
        annotated.is_continuation.set(line.is_continuation);
        annotated.first_start_column.set(line.first_start_column);
        first.previous.set(None);
        let mut current = first;
        if let Some(node) = first_node {
            annotated.add_children(arenas, node, current);
        }
        for node in nodes {
            if node.tok.macro_parent.get() {
                annotated.contains_macro_call.set(true);
            }
            current.next.set(Some(node.tok));
            node.tok.previous.set(Some(current));
            current = node.tok;
            annotated.add_children(arenas, node, current);
        }
        annotated.last.set(current);
        current.next.set(None);
        annotated
    }

    fn add_children(&self, arenas: &'a Arenas<'a>, node: &UnwrappedLineNode<'a>, current: Tok<'a>) {
        current.children.borrow_mut().clear();
        for child in &node.children {
            if child.tokens.is_empty() {
                continue;
            }
            let child = Self::new(arenas, child);
            self.children.borrow_mut().push(child);
            if child.contains_macro_call.get() {
                self.contains_macro_call.set(true);
            }
            current.children.borrow_mut().push(child);
        }
    }

    pub fn release(&self) {
        for child in self.children.borrow().iter() {
            child.release();
        }
        let mut current = Some(self.first);
        while let Some(tok) = current {
            tok.children.borrow_mut().clear();
            *tok.role.borrow_mut() = None;
            current = tok.next.get();
        }
    }

    pub fn last(&self) -> Tok<'a> {
        self.last.get()
    }

    pub fn is(&self, line_type: LineType) -> bool {
        self.line_type.get() == line_type
    }

    pub fn size(&self) -> usize {
        1 + self
            .children
            .borrow()
            .iter()
            .map(|child| child.size())
            .sum::<usize>()
    }

    pub fn is_comment(&self) -> bool {
        self.first.is(Kind::Comment) && self.first.next_non_comment().is_none()
    }

    pub fn starts_with<S: Sequence>(&self, sequence: S) -> bool {
        self.first.starts_sequence(sequence)
    }

    pub fn ends_with<S: Sequence>(&self, sequence: S) -> bool {
        self.last().ends_sequence(sequence)
    }

    pub fn might_be_function_definition(&self) -> bool {
        !self.ends_with((Kind::Semi,))
    }

    pub fn starts_with_namespace(&self) -> bool {
        self.starts_with((Kind::KwNamespace,))
            || self.starts_with((TT::NamespaceMacro,))
            || self.starts_with((Kind::KwInline, Kind::KwNamespace))
            || self.starts_with((Kind::KwExport, Kind::KwNamespace))
    }

    pub fn starts_with_export_block(&self) -> bool {
        self.starts_with((Kind::KwExport, Kind::LBrace))
    }

    pub fn first_non_comment(&self) -> Option<Tok<'a>> {
        if self.first.is(Kind::Comment) {
            self.first.next_non_comment()
        } else {
            Some(self.first)
        }
    }

    pub fn last_non_comment(&self) -> Option<Tok<'a>> {
        if self.last().is(Kind::Comment) {
            self.last().previous_non_comment()
        } else {
            Some(self.last())
        }
    }

    pub fn ends_with_any(&self, kinds: &[Kind]) -> bool {
        Some(self.last()).is(kinds)
    }
}
