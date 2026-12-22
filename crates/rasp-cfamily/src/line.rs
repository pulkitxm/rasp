/*! Unwrapped and annotated lines, ported from `clang/lib/Format/UnwrappedLineParser.h` and
`clang/lib/Format/TokenAnnotator.h` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::cell::{Cell, RefCell};

use crate::kinds::{Kind, TT};
use crate::token::{Arenas, OptTok, Sequence, Tok};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    pub fn new(arenas: &'a Arenas<'a>, line: &UnwrappedLine<'a>) -> Line<'a> {
        let first = line.tokens[0].tok;
        let annotated: Line<'a> = arenas.lines.alloc(Self {
            first,
            last: Cell::new(first),
            children: RefCell::default(),
            line_type: Cell::new(LineType::Other),
            level: Cell::new(line.level),
            pp_level: Cell::new(line.pp_level),
            matching_opening_block_line_index: Cell::new(line.matching_opening_block_line_index),
            matching_closing_block_line_index: Cell::new(line.matching_closing_block_line_index),
            in_pp_directive: Cell::new(line.in_pp_directive),
            in_pragma_directive: Cell::new(line.in_pragma_directive),
            in_macro_body: Cell::new(line.in_macro_body),
            is_module_or_import_decl: Cell::new(line.is_module_or_import_decl),
            must_be_declaration: Cell::new(line.must_be_declaration),
            might_be_function_decl: Cell::new(false),
            is_multi_variable_decl_stmt: Cell::new(false),
            contains_macro_call: Cell::new(false),
            computed: Cell::new(false),
            affected: Cell::new(true),
            leading_empty_lines_affected: Cell::new(true),
            children_affected: Cell::new(!line.in_pp_directive),
            return_type_wrapped: Cell::new(false),
            is_continuation: Cell::new(line.is_continuation),
            first_start_column: Cell::new(line.first_start_column),
        });
        first.previous.set(None);
        let mut current = first;
        annotated.add_children(arenas, &line.tokens[0], current);
        for node in &line.tokens[1..] {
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
