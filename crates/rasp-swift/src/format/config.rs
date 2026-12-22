use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Indent {
    Tabs(usize),
    Spaces(usize),
}

impl Indent {
    pub const fn count(self) -> usize {
        match self {
            Self::Tabs(count) | Self::Spaces(count) => count,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MultilineStringReflowBehavior {
    Never,
    OnlyLinesOverLength,
    Always,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileScopedAccessLevel {
    Private,
    Fileprivate,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each flag is a key of the configuration file"
)]
pub struct Configuration {
    pub rules: BTreeMap<String, bool>,
    pub maximum_blank_lines: usize,
    pub line_length: usize,
    pub tab_width: usize,
    pub indentation: Indent,
    pub spaces_before_end_of_line_comments: usize,
    pub respects_existing_line_breaks: bool,
    pub line_break_before_control_flow_keywords: bool,
    pub line_break_before_each_argument: bool,
    pub line_break_before_each_generic_requirement: bool,
    pub line_break_between_declaration_attributes: bool,
    pub prioritize_keeping_function_output_together: bool,
    pub indent_conditional_compilation_blocks: bool,
    pub line_break_around_multiline_expression_chain_components: bool,
    pub file_scoped_declaration_privacy: FileScopedAccessLevel,
    pub indent_switch_case_labels: bool,
    pub spaces_around_range_formation_operators: bool,
    pub no_assignment_in_expressions_allowed_functions: Vec<String>,
    pub multi_element_collection_trailing_commas: bool,
    pub reflow_multiline_string_literals: MultilineStringReflowBehavior,
    pub indent_blank_lines: bool,
}
