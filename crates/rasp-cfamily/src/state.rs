/*! Layout state, ported from `clang/lib/Format/ContinuationIndenter.h` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::cmp::Ordering;
use std::ops::{Add, AddAssign, Sub};

use crate::kinds::Prec;
use crate::line::Line;
use crate::token::{Tok, same_tok};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Indentation {
    pub total: u32,
    pub indented_from: u32,
}

impl Indentation {
    pub const fn new(total: u32, indented_from: u32) -> Self {
        Self {
            total,
            indented_from,
        }
    }

    pub const fn spaces(spaces: u32) -> Self {
        Self::new(spaces, spaces)
    }

    #[must_use]
    pub const fn add_padding(self, spaces: u32) -> Self {
        Self::new(self.total.wrapping_add(spaces), self.indented_from)
    }
}

impl PartialOrd for Indentation {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Indentation {
    fn cmp(&self, other: &Self) -> Ordering {
        self.total
            .cmp(&other.total)
            .then(other.indented_from.cmp(&self.indented_from))
    }
}

impl Add<u32> for Indentation {
    type Output = Self;

    fn add(self, spaces: u32) -> Self {
        Self::new(self.total.wrapping_add(spaces), self.total)
    }
}

impl Sub<u32> for Indentation {
    type Output = Self;

    fn sub(self, spaces: u32) -> Self {
        Self::new(self.total.wrapping_sub(spaces), self.total)
    }
}

impl AddAssign<u32> for Indentation {
    fn add_assign(&mut self, spaces: u32) {
        *self = *self + spaces;
    }
}

#[derive(Clone)]
pub struct ParenState<'a> {
    pub tok: Option<Tok<'a>>,
    pub indent: Indentation,
    pub aligned_to: Option<Tok<'a>>,
    pub last_space: u32,
    pub nested_block_indent: u32,
    pub first_less_less: u32,
    pub question_column: u32,
    pub colon_pos: u32,
    pub start_of_function_call: u32,
    pub start_of_array_subscripts: u32,
    pub nested_name_specifier_continuation: u32,
    pub call_continuation: u32,
    pub variable_pos: u32,
    pub precedence: Prec,
    pub break_before_closing_brace: bool,
    pub break_before_closing_paren: bool,
    pub break_before_closing_angle: bool,
    pub avoid_bin_packing: bool,
    pub break_before_parameter: bool,
    pub no_line_break: bool,
    pub no_line_break_in_operand: bool,
    pub last_operator_wrapped: bool,
    pub contains_line_break: bool,
    pub contains_unwrapped_builder: bool,
    pub align_colons: bool,
    pub objc_selector_name_found: bool,
    pub has_multiple_nested_blocks: bool,
    pub nested_block_inlined: bool,
    pub is_inside_objc_array_literal: bool,
    pub is_chained_conditional: bool,
    pub is_wrapped_conditional: bool,
    pub unindent_operator: bool,
}

impl<'a> ParenState<'a> {
    pub const fn new(
        tok: Option<Tok<'a>>,
        indent: Indentation,
        last_space: u32,
        avoid_bin_packing: bool,
        no_line_break: bool,
    ) -> Self {
        Self {
            tok,
            indent,
            aligned_to: None,
            last_space,
            nested_block_indent: indent.total,
            first_less_less: 0,
            question_column: 0,
            colon_pos: 0,
            start_of_function_call: 0,
            start_of_array_subscripts: 0,
            nested_name_specifier_continuation: 0,
            call_continuation: 0,
            variable_pos: 0,
            precedence: Prec::Unknown,
            break_before_closing_brace: false,
            break_before_closing_paren: false,
            break_before_closing_angle: false,
            avoid_bin_packing,
            break_before_parameter: false,
            no_line_break,
            no_line_break_in_operand: false,
            last_operator_wrapped: true,
            contains_line_break: false,
            contains_unwrapped_builder: false,
            align_colons: true,
            objc_selector_name_found: false,
            has_multiple_nested_blocks: false,
            nested_block_inlined: false,
            is_inside_objc_array_literal: false,
            is_chained_conditional: false,
            is_wrapped_conditional: false,
            unindent_operator: false,
        }
    }

    pub fn is_same(&self, other: &Self) -> bool {
        self.numbers() == other.numbers()
            && self.flags() == other.flags()
            && same_tok(self.tok, other.tok)
            && same_tok(self.aligned_to, other.aligned_to)
            && self.precedence == other.precedence
    }

    const fn numbers(&self) -> [u32; 12] {
        [
            self.indent.total,
            self.indent.indented_from,
            self.last_space,
            self.nested_block_indent,
            self.first_less_less,
            self.question_column,
            self.colon_pos,
            self.start_of_function_call,
            self.start_of_array_subscripts,
            self.nested_name_specifier_continuation,
            self.call_continuation,
            self.variable_pos,
        ]
    }

    const fn flags(&self) -> [bool; 18] {
        [
            self.break_before_closing_brace,
            self.break_before_closing_paren,
            self.break_before_closing_angle,
            self.avoid_bin_packing,
            self.break_before_parameter,
            self.no_line_break,
            self.no_line_break_in_operand,
            self.last_operator_wrapped,
            self.contains_line_break,
            self.contains_unwrapped_builder,
            self.align_colons,
            self.objc_selector_name_found,
            self.has_multiple_nested_blocks,
            self.nested_block_inlined,
            self.is_inside_objc_array_literal,
            self.is_chained_conditional,
            self.is_wrapped_conditional,
            self.unindent_operator,
        ]
    }

    pub fn equivalent(&self, other: &Self) -> bool {
        self.indent == other.indent
            && self.last_space == other.last_space
            && self.nested_block_indent == other.nested_block_indent
            && self.first_less_less == other.first_less_less
            && same_tok(self.aligned_to, other.aligned_to)
            && self.break_before_closing_brace == other.break_before_closing_brace
            && self.break_before_closing_paren == other.break_before_closing_paren
            && self.break_before_closing_angle == other.break_before_closing_angle
            && self.question_column == other.question_column
            && self.avoid_bin_packing == other.avoid_bin_packing
            && self.break_before_parameter == other.break_before_parameter
            && self.no_line_break == other.no_line_break
            && self.last_operator_wrapped == other.last_operator_wrapped
            && self.colon_pos == other.colon_pos
            && self.start_of_function_call == other.start_of_function_call
            && self.start_of_array_subscripts == other.start_of_array_subscripts
            && self.call_continuation == other.call_continuation
            && self.variable_pos == other.variable_pos
            && self.contains_line_break == other.contains_line_break
            && self.contains_unwrapped_builder == other.contains_unwrapped_builder
            && self.nested_block_inlined == other.nested_block_inlined
            && self.is_chained_conditional == other.is_chained_conditional
            && self.is_wrapped_conditional == other.is_wrapped_conditional
            && self.unindent_operator == other.unindent_operator
    }
}

#[derive(Clone)]
pub struct ParenStack<'a> {
    pub outer: Vec<ParenState<'a>>,
    pub top: ParenState<'a>,
}

impl<'a> ParenStack<'a> {
    pub const fn new(bottom: ParenState<'a>) -> Self {
        Self {
            outer: Vec::new(),
            top: bottom,
        }
    }

    pub const fn depth(&self) -> usize {
        self.outer.len() + 1
    }

    pub fn parent(&self) -> Option<&ParenState<'a>> {
        self.outer.last()
    }

    pub fn parent_and_top(&mut self) -> Option<(&mut ParenState<'a>, &mut ParenState<'a>)> {
        self.outer.last_mut().zip(Some(&mut self.top))
    }

    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &ParenState<'a>> {
        self.outer.iter().chain(std::iter::once(&self.top))
    }

    pub fn push(&mut self, paren: ParenState<'a>) {
        self.outer.push(std::mem::replace(&mut self.top, paren));
    }

    pub fn pop(&mut self) {
        if let Some(parent) = self.outer.pop() {
            self.top = parent;
        }
    }
}

#[derive(Clone)]
pub struct LineState<'a> {
    pub column: u32,
    pub next_token: Option<Tok<'a>>,
    pub no_continuation: bool,
    pub start_of_line_level: u32,
    pub lowest_level_on_line: u32,
    pub start_of_string_literal: u32,
    pub no_line_break: bool,
    pub stack: ParenStack<'a>,
    pub ignore_stack_for_comparison: bool,
    pub first_indent: u32,
    pub line: Line<'a>,
}

impl<'a> LineState<'a> {
    pub const fn top(&self) -> &ParenState<'a> {
        &self.stack.top
    }

    pub const fn top_mut(&mut self) -> &mut ParenState<'a> {
        &mut self.stack.top
    }
}
