use crate::line::Line;
use crate::state::LineState;
use crate::style::FormatStyle;
use crate::token::Arenas;
use crate::whitespace::WhitespaceManager;
pub struct ContinuationIndenter<'a, 's> {
    pub arenas: &'a Arenas<'a>,
    pub style: &'s FormatStyle,
    pub code: &'a str,
    pub whitespaces: &'s WhitespaceManager<'a, 's>,
    pub bin_pack: bool,
}
impl<'a, 's> ContinuationIndenter<'a, 's> {
    pub fn new(
        arenas: &'a Arenas<'a>,
        style: &'s FormatStyle,
        code: &'a str,
        whitespaces: &'s WhitespaceManager<'a, 's>,
        bin_pack_inconclusive_functions: bool,
    ) -> Self {
        Self {
            arenas,
            style,
            code,
            whitespaces,
            bin_pack: bin_pack_inconclusive_functions,
        }
    }
    pub fn get_initial_state(
        &self,
        _first_indent: u32,
        _first_start_column: u32,
        line: Line<'a>,
        _dry_run: bool,
    ) -> LineState<'a> {
        LineState {
            column: 0,
            next_token: None,
            no_continuation: false,
            start_of_line_level: 0,
            lowest_level_on_line: 0,
            start_of_string_literal: 0,
            no_line_break: false,
            stack: vec![],
            ignore_stack_for_comparison: false,
            first_indent: 0,
            line,
        }
    }
    pub fn can_break(&self, _state: &LineState<'a>) -> bool {
        false
    }
    pub fn must_break(&self, _state: &LineState<'a>) -> bool {
        false
    }
    pub fn add_token_to_state(
        &self,
        _state: &mut LineState<'a>,
        _newline: bool,
        _dry_run: bool,
        _extra_spaces: u32,
    ) -> u32 {
        0
    }
    pub fn get_column_limit(&self, _state: &LineState<'a>) -> u32 {
        self.style.column_limit
    }
}
