/*! Style options, ported from `clang/include/clang/Format/Format.h` and
`clang/include/clang/Tooling/Inclusions/IncludeStyle.h` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::ops::Deref;
use std::sync::Arc;

use crate::kinds::Kind;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Words(Arc<Vec<String>>);

impl Words {
    pub fn to_mut(&mut self) -> &mut Vec<String> {
        Arc::make_mut(&mut self.0)
    }
}

impl From<Vec<String>> for Words {
    fn from(words: Vec<String>) -> Self {
        Self(Arc::new(words))
    }
}

impl Deref for Words {
    type Target = [String];

    fn deref(&self) -> &[String] {
        &self.0
    }
}

impl<'a> IntoIterator for &'a Words {
    type Item = &'a String;
    type IntoIter = std::slice::Iter<'a, String>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ArrayInitializerAlignmentStyle {
    #[default]
    Left,
    Right,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EscapedNewlineAlignmentStyle {
    #[default]
    DontAlign,
    Left,
    LeftWithLastLine,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OperandAlignmentStyle {
    #[default]
    DontAlign,
    Align,
    AlignAfterOperator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrailingCommentsAlignmentKinds {
    #[default]
    Leave,
    Always,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BreakBeforeNoexceptSpecifierStyle {
    #[default]
    Never,
    OnlyWithParen,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PartialOrd, Ord)]
pub enum ShortBlockStyle {
    #[default]
    Never,
    Empty,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShortIfStyle {
    #[default]
    Never,
    WithoutElse,
    OnlyFirstIf,
    AllIfsAndElse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PartialOrd, Ord)]
pub enum ShortLambdaStyle {
    #[default]
    None,
    Empty,
    Inline,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PartialOrd, Ord)]
pub enum ShortRecordStyle {
    #[default]
    Never,
    EmptyAndAttached,
    Empty,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DefinitionReturnTypeBreakingStyle {
    #[default]
    None,
    All,
    TopLevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReturnTypeBreakingStyle {
    #[default]
    None,
    Automatic,
    ExceptShortType,
    All,
    TopLevel,
    AllDefinitions,
    TopLevelDefinitions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BreakTemplateDeclarationsStyle {
    #[default]
    Leave,
    No,
    MultiLine,
    Yes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BitFieldColonSpacingStyle {
    #[default]
    Both,
    None,
    Before,
    After,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BraceWrappingAfterControlStatementStyle {
    #[default]
    Never,
    MultiLine,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AttributeBreakingStyle {
    #[default]
    Always,
    Leave,
    LeaveAll,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BinPackStyle {
    #[default]
    Auto,
    Always,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BinaryOperatorStyle {
    #[default]
    None,
    NonAssignment,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BraceBreakingStyle {
    #[default]
    Attach,
    Linux,
    Mozilla,
    Stroustrup,
    Allman,
    Whitesmiths,
    GNU,
    WebKit,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BreakBeforeConceptDeclarationsStyle {
    #[default]
    Never,
    Allowed,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BreakBeforeInlineASMColonStyle {
    #[default]
    Never,
    OnlyMultiline,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BreakBeforeReturnTypeStyle {
    #[default]
    None,
    All,
    TopLevel,
    AllDefinitions,
    TopLevelDefinitions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BreakBinaryOperationsStyle {
    #[default]
    Never,
    OnePerLine,
    RespectPrecedence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BreakConstructorInitializersStyle {
    #[default]
    BeforeColon,
    BeforeComma,
    AfterColon,
    AfterComma,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BreakInheritanceListStyle {
    #[default]
    BeforeColon,
    BeforeComma,
    AfterColon,
    AfterComma,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BracedListStyle {
    #[default]
    Block,
    FunctionCall,
    AlignFirstComment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EmptyLineAfterAccessModifierStyle {
    #[default]
    Never,
    Leave,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EmptyLineBeforeAccessModifierStyle {
    #[default]
    Never,
    Leave,
    LogicalBlock,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EnumTrailingCommaStyle {
    #[default]
    Leave,
    Insert,
    Remove,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IndentExternBlockStyle {
    #[default]
    AfterExternBlock,
    NoIndent,
    Indent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IndentGotoLabelStyle {
    #[default]
    NoIndent,
    OuterIndent,
    InnerIndent,
    HalfIndent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PPDirectiveIndentStyle {
    #[default]
    None,
    AfterHash,
    BeforeHash,
    Leave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TrailingCommaStyle {
    #[default]
    None,
    Wrapped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum JavaScriptQuoteStyle {
    #[default]
    Leave,
    Single,
    Double,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LambdaBodyIndentationKind {
    #[default]
    Signature,
    OuterScope,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PartialOrd, Ord, Hash)]
pub enum LanguageKind {
    #[default]
    None,
    C,
    Cpp,
    CSharp,
    Java,
    JavaScript,
    Json,
    ObjC,
    Proto,
    TableGen,
    TextProto,
    Verilog,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PartialOrd, Ord)]
pub enum LineEndingStyle {
    #[default]
    LF,
    CRLF,
    DeriveLF,
    DeriveCRLF,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NamespaceIndentationKind {
    #[default]
    None,
    Inner,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NumericLiteralComponentStyle {
    #[default]
    Leave,
    Upper,
    Lower,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BinPackArgumentsStyle {
    #[default]
    BinPack,
    OnePerLine,
    UseBreakAfter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PackConstructorInitializersStyle {
    #[default]
    Never,
    BinPack,
    CurrentLine,
    NextLine,
    NextLineOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BinPackParametersStyle {
    #[default]
    BinPack,
    OnePerLine,
    AlwaysOnePerLine,
    UseBreakAfter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PointerAlignmentStyle {
    #[default]
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QualifierAlignmentStyle {
    #[default]
    Leave,
    Left,
    Right,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReferenceAlignmentStyle {
    #[default]
    Pointer,
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReflowCommentsStyle {
    #[default]
    Never,
    IndentOnly,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RemoveParenthesesStyle {
    #[default]
    Leave,
    MultipleParentheses,
    ReturnStatement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RequiresClausePositionStyle {
    #[default]
    OwnLine,
    OwnLineWithBrace,
    WithPreceding,
    WithFollowing,
    SingleLine,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RequiresExpressionIndentationKind {
    #[default]
    OuterScope,
    Keyword,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SeparateDefinitionStyle {
    #[default]
    Leave,
    Always,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortJavaStaticImportOptions {
    #[default]
    Before,
    After,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortUsingDeclarationsOptions {
    #[default]
    Never,
    Lexicographic,
    LexicographicNumeric,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpaceAroundPointerQualifiersStyle {
    #[default]
    Default,
    Before,
    After,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpaceBeforeParensStyle {
    #[default]
    Never,
    ControlStatements,
    ControlStatementsExceptControlMacros,
    NonEmptyParentheses,
    Always,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpaceInEmptyBracesStyle {
    #[default]
    Always,
    Block,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpacesInAnglesStyle {
    #[default]
    Never,
    Always,
    Leave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpacesInParensStyle {
    #[default]
    Never,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, PartialOrd, Ord)]
pub enum LanguageStandard {
    #[default]
    Cpp03,
    Cpp11,
    Cpp14,
    Cpp17,
    Cpp20,
    Cpp23,
    Cpp26,
    Latest,
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DAGArgStyle {
    #[default]
    DontBreak,
    BreakElements,
    BreakAll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UseTabStyle {
    #[default]
    Never,
    ForIndentation,
    ForContinuationAndIndentation,
    AlignWithSpaces,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WrapNamespaceBodyWithEmptyLinesStyle {
    #[default]
    Never,
    Always,
    Leave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AlignConsecutiveStyle {
    pub enabled: bool,
    pub across_empty_lines: bool,
    pub across_comments: bool,
    pub align_compound: bool,
    pub align_function_declarations: bool,
    pub align_function_pointers: bool,
    pub enum_assignments: bool,
    pub pad_operators: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShortCaseStatementsAlignmentStyle {
    pub enabled: bool,
    pub across_empty_lines: bool,
    pub across_comments: bool,
    pub align_case_arrows: bool,
    pub align_case_colons: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TrailingCommentsAlignmentStyle {
    pub kind: TrailingCommentsAlignmentKinds,
    pub over_empty_lines: u32,
    pub align_pp_and_not_pp: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShortFunctionStyle {
    pub empty: bool,
    pub inline: bool,
    pub other: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BraceWrapping {
    pub after_case_label: bool,
    pub after_class: bool,
    pub after_control_statement: BraceWrappingAfterControlStatementStyle,
    pub after_enum: bool,
    pub after_function: bool,
    pub after_namespace: bool,
    pub after_objc_declaration: bool,
    pub after_struct: bool,
    pub after_union: bool,
    pub after_extern_block: bool,
    pub before_catch: bool,
    pub before_else: bool,
    pub before_lambda_body: bool,
    pub before_while: bool,
    pub indent_braces: bool,
    pub split_empty_function: bool,
    pub split_empty_record: bool,
    pub split_empty_namespace: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BinaryOperationBreakRule {
    pub operators: Vec<Kind>,
    pub style: BreakBinaryOperationsStyle,
    pub min_chain_length: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BreakBinaryOperationsOptions {
    pub default: BreakBinaryOperationsStyle,
    pub per_operator: Vec<BinaryOperationBreakRule>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IntegerLiteralSeparatorStyle {
    pub binary: i8,
    pub binary_min_digits_insert: i8,
    pub binary_max_digits_remove: i8,
    pub decimal: i8,
    pub decimal_min_digits_insert: i8,
    pub decimal_max_digits_remove: i8,
    pub hex: i8,
    pub hex_min_digits_insert: i8,
    pub hex_max_digits_remove: i8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeepEmptyLinesStyle {
    pub at_end_of_file: bool,
    pub at_start_of_block: bool,
    pub at_start_of_file: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NumericLiteralCaseStyle {
    pub exponent_letter: NumericLiteralComponentStyle,
    pub hex_digit: NumericLiteralComponentStyle,
    pub prefix: NumericLiteralComponentStyle,
    pub suffix: NumericLiteralComponentStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PackArgumentsStyle {
    pub bin_pack: BinPackArgumentsStyle,
    pub break_after: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PackParametersStyle {
    pub bin_pack: BinPackParametersStyle,
    pub break_after: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RawStringFormat {
    pub language: LanguageKind,
    pub delimiters: Vec<String>,
    pub enclosing_functions: Vec<String>,
    pub canonical_delimiter: String,
    pub based_on_style: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SortIncludesOptions {
    pub enabled: bool,
    pub ignore_case: bool,
    pub ignore_extension: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpaceBeforeParensCustom {
    pub after_control_statements: bool,
    pub after_foreach_macros: bool,
    pub after_function_declaration_name: bool,
    pub after_function_definition_name: bool,
    pub after_if_macros: bool,
    pub after_not: bool,
    pub after_overloaded_operator: bool,
    pub after_placement_operator: bool,
    pub after_requires_in_clause: bool,
    pub after_requires_in_expression: bool,
    pub before_non_empty_parentheses: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpacesInLineComment {
    pub minimum: u32,
    pub maximum: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpacesInParensCustom {
    pub except_double_parentheses: bool,
    pub in_conditional_statements: bool,
    pub in_cstyle_casts: bool,
    pub in_empty_parentheses: bool,
    pub other: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FormatStyle {
    pub inherit_config: String,
    pub access_modifier_offset: i32,
    pub align_after_open_bracket: bool,
    pub align_array_of_structures: ArrayInitializerAlignmentStyle,
    pub align_consecutive_assignments: AlignConsecutiveStyle,
    pub align_consecutive_bit_fields: AlignConsecutiveStyle,
    pub align_consecutive_declarations: AlignConsecutiveStyle,
    pub align_consecutive_macros: AlignConsecutiveStyle,
    pub align_consecutive_short_case_statements: ShortCaseStatementsAlignmentStyle,
    pub align_consecutive_table_gen_breaking_dag_arg_colons: AlignConsecutiveStyle,
    pub align_consecutive_table_gen_cond_operator_colons: AlignConsecutiveStyle,
    pub align_consecutive_table_gen_definition_colons: AlignConsecutiveStyle,
    pub align_escaped_newlines: EscapedNewlineAlignmentStyle,
    pub align_operands: OperandAlignmentStyle,
    pub align_trailing_comments: TrailingCommentsAlignmentStyle,
    pub allow_all_arguments_on_next_line: bool,
    pub allow_all_parameters_of_declaration_on_next_line: bool,
    pub allow_break_before_noexcept_specifier: BreakBeforeNoexceptSpecifierStyle,
    pub allow_break_before_qt_property: bool,
    pub allow_short_blocks_on_a_single_line: ShortBlockStyle,
    pub allow_short_case_expression_on_a_single_line: bool,
    pub allow_short_case_labels_on_a_single_line: bool,
    pub allow_short_compound_requirement_on_a_single_line: bool,
    pub allow_short_enums_on_a_single_line: bool,
    pub allow_short_functions_on_a_single_line: ShortFunctionStyle,
    pub allow_short_if_statements_on_a_single_line: ShortIfStyle,
    pub allow_short_lambdas_on_a_single_line: ShortLambdaStyle,
    pub allow_short_loops_on_a_single_line: bool,
    pub allow_short_namespaces_on_a_single_line: bool,
    pub allow_short_record_on_a_single_line: ShortRecordStyle,
    pub always_break_after_definition_return_type: DefinitionReturnTypeBreakingStyle,
    pub always_break_before_multiline_strings: bool,
    pub attribute_macros: Words,
    pub bin_pack_long_braced_list: bool,
    pub bit_field_colon_spacing: BitFieldColonSpacingStyle,
    pub braced_initializer_indent_width: i32,
    pub brace_wrapping: BraceWrapping,
    pub break_adjacent_string_literals: bool,
    pub break_after_attributes: AttributeBreakingStyle,
    pub break_after_open_bracket_braced_list: bool,
    pub break_after_open_bracket_function: bool,
    pub break_after_open_bracket_if: bool,
    pub break_after_open_bracket_loop: bool,
    pub break_after_open_bracket_switch: bool,
    pub break_after_return_type: ReturnTypeBreakingStyle,
    pub break_arrays: bool,
    pub break_before_binary_operators: BinaryOperatorStyle,
    pub break_before_braces: BraceBreakingStyle,
    pub break_before_close_bracket_braced_list: bool,
    pub break_before_close_bracket_function: bool,
    pub break_before_close_bracket_if: bool,
    pub break_before_close_bracket_loop: bool,
    pub break_before_close_bracket_switch: bool,
    pub break_before_concept_declarations: BreakBeforeConceptDeclarationsStyle,
    pub break_before_inline_asm_colon: BreakBeforeInlineASMColonStyle,
    pub break_before_return_type: BreakBeforeReturnTypeStyle,
    pub break_before_template_closer: bool,
    pub break_before_ternary_operators: bool,
    pub break_binary_operations: BreakBinaryOperationsOptions,
    pub break_constructor_initializers: BreakConstructorInitializersStyle,
    pub break_function_declaration_parameters: bool,
    pub break_function_definition_parameters: bool,
    pub break_after_java_field_annotations: bool,
    pub break_string_literals: bool,
    pub column_limit: u32,
    pub comment_pragmas: String,
    pub break_inheritance_list: BreakInheritanceListStyle,
    pub break_template_declarations: BreakTemplateDeclarationsStyle,
    pub compact_namespaces: bool,
    pub constructor_initializer_indent_width: u32,
    pub continuation_indent_width: u32,
    pub cpp11_braced_list_style: BracedListStyle,
    pub derive_pointer_alignment: bool,
    pub disable_format: bool,
    pub empty_line_after_access_modifier: EmptyLineAfterAccessModifierStyle,
    pub empty_line_before_access_modifier: EmptyLineBeforeAccessModifierStyle,
    pub enum_trailing_comma: EnumTrailingCommaStyle,
    pub experimental_auto_detect_bin_packing: bool,
    pub fix_namespace_comments: bool,
    pub for_each_macros: Words,
    pub include_style: IncludeStyle,
    pub if_macros: Words,
    pub indent_access_modifiers: bool,
    pub indent_case_blocks: bool,
    pub indent_case_labels: bool,
    pub indent_export_block: bool,
    pub indent_extern_block: IndentExternBlockStyle,
    pub indent_goto_labels: IndentGotoLabelStyle,
    pub indent_pp_directives: PPDirectiveIndentStyle,
    pub indent_requires_clause: bool,
    pub indent_width: u32,
    pub indent_wrapped_function_names: bool,
    pub insert_braces: bool,
    pub insert_newline_at_eof: bool,
    pub insert_trailing_commas: TrailingCommaStyle,
    pub integer_literal_separator: IntegerLiteralSeparatorStyle,
    pub java_import_groups: Vec<String>,
    pub java_script_quotes: JavaScriptQuoteStyle,
    pub java_script_wrap_imports: bool,
    pub keep_empty_lines: KeepEmptyLinesStyle,
    pub keep_form_feed: bool,
    pub lambda_body_indentation: LambdaBodyIndentationKind,
    pub language: LanguageKind,
    pub line_ending: LineEndingStyle,
    pub macro_block_begin: String,
    pub macro_block_end: String,
    pub macros: Words,
    pub macros_skipped_by_remove_parentheses: Words,
    pub max_empty_lines_to_keep: u32,
    pub namespace_indentation: NamespaceIndentationKind,
    pub namespace_macros: Words,
    pub numeric_literal_case: NumericLiteralCaseStyle,
    pub objc_bin_pack_protocol_list: BinPackStyle,
    pub objc_block_indent_width: u32,
    pub objc_break_before_nested_block_param: bool,
    pub objc_property_attribute_order: Vec<String>,
    pub objc_space_after_method_declaration_prefix: bool,
    pub objc_space_after_property: bool,
    pub objc_space_before_protocol_list: bool,
    pub one_line_format_off_regex: String,
    pub pack_arguments: PackArgumentsStyle,
    pub pack_constructor_initializers: PackConstructorInitializersStyle,
    pub pack_parameters: PackParametersStyle,
    pub penalty_break_assignment: u32,
    pub penalty_break_before_first_call_parameter: u32,
    pub penalty_break_before_member_access: u32,
    pub penalty_break_comment: u32,
    pub penalty_break_first_less_less: u32,
    pub penalty_break_open_parenthesis: u32,
    pub penalty_break_scope_resolution: u32,
    pub penalty_break_string: u32,
    pub penalty_break_template_declaration: u32,
    pub penalty_excess_character: u32,
    pub penalty_indented_whitespace: u32,
    pub penalty_return_type_on_its_own_line: u32,
    pub pointer_alignment: PointerAlignmentStyle,
    pub may_be_c: bool,
    pub pp_indent_width: i32,
    pub qualifier_alignment: QualifierAlignmentStyle,
    pub qualifier_order: Vec<String>,
    pub raw_string_formats: Vec<RawStringFormat>,
    pub reference_alignment: ReferenceAlignmentStyle,
    pub reflow_comments: ReflowCommentsStyle,
    pub remove_braces_llvm: bool,
    pub remove_empty_lines_in_unwrapped_lines: bool,
    pub remove_parentheses: RemoveParenthesesStyle,
    pub remove_semicolon: bool,
    pub requires_clause_position: RequiresClausePositionStyle,
    pub requires_expression_indentation: RequiresExpressionIndentationKind,
    pub separate_definition_blocks: SeparateDefinitionStyle,
    pub short_namespace_lines: u32,
    pub skip_macro_definition_body: bool,
    pub sort_includes: SortIncludesOptions,
    pub sort_java_static_import: SortJavaStaticImportOptions,
    pub sort_using_declarations: SortUsingDeclarationsOptions,
    pub space_after_cstyle_cast: bool,
    pub space_after_logical_not: bool,
    pub space_after_operator_keyword: bool,
    pub space_after_template_keyword: bool,
    pub space_around_pointer_qualifiers: SpaceAroundPointerQualifiersStyle,
    pub space_before_assignment_operators: bool,
    pub space_before_case_colon: bool,
    pub space_before_cpp11_braced_list: bool,
    pub space_before_ctor_initializer_colon: bool,
    pub space_before_enum_underlying_type_colon: bool,
    pub space_before_inheritance_colon: bool,
    pub space_before_json_colon: bool,
    pub space_before_parens: SpaceBeforeParensStyle,
    pub space_before_parens_options: SpaceBeforeParensCustom,
    pub space_before_square_brackets: bool,
    pub space_before_range_based_for_loop_colon: bool,
    pub space_in_empty_braces: SpaceInEmptyBracesStyle,
    pub spaces_before_trailing_comments: u32,
    pub spaces_in_angles: SpacesInAnglesStyle,
    pub spaces_in_container_literals: bool,
    pub spaces_in_line_comment_prefix: SpacesInLineComment,
    pub spaces_in_parens: SpacesInParensStyle,
    pub spaces_in_parens_options: SpacesInParensCustom,
    pub spaces_in_square_brackets: bool,
    pub standard: LanguageStandard,
    pub statement_attribute_like_macros: Words,
    pub statement_macros: Words,
    pub table_gen_breaking_dag_arg_operators: Vec<String>,
    pub table_gen_break_inside_dag_arg: DAGArgStyle,
    pub tab_width: u32,
    pub template_names: Words,
    pub type_names: Words,
    pub typename_macros: Words,
    pub use_tab: UseTabStyle,
    pub variable_templates: Words,
    pub verilog_break_between_instance_ports: bool,
    pub whitespace_sensitive_macros: Words,
    pub wrap_namespace_body_with_empty_lines: WrapNamespaceBodyWithEmptyLinesStyle,
    pub style_set: Option<Arc<Vec<(LanguageKind, FormatStyle)>>>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IncludeBlocksStyle {
    #[default]
    Preserve,
    Merge,
    Regroup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MainIncludeCharDiscriminator {
    #[default]
    Quote,
    AngleBracket,
    Any,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IncludeCategory {
    pub regex: String,
    pub priority: i32,
    pub sort_priority: i32,
    pub regex_is_case_sensitive: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IncludeStyle {
    pub include_blocks: IncludeBlocksStyle,
    pub include_categories: Vec<IncludeCategory>,
    pub include_is_main_regex: String,
    pub include_is_main_source_regex: String,
    pub main_include_char: MainIncludeCharDiscriminator,
}

impl FormatStyle {
    pub fn loop_macros(&self) -> impl Iterator<Item = &str> {
        self.for_each_macros
            .iter()
            .chain(&self.if_macros)
            .map(String::as_str)
    }

    #[must_use]
    pub fn language_style(&self, language: LanguageKind) -> Option<Self> {
        let set = self.style_set.as_ref()?;
        let mut style = set
            .iter()
            .find(|(kind, _)| *kind == language)
            .map(|(_, style)| style.clone())?;
        style.style_set.clone_from(&self.style_set);
        Some(style)
    }

    #[must_use]
    pub const fn is_cpp(&self) -> bool {
        matches!(
            self.language,
            LanguageKind::Cpp | LanguageKind::C | LanguageKind::ObjC
        )
    }

    #[must_use]
    pub const fn is_text_proto(&self) -> bool {
        matches!(self.language, LanguageKind::TextProto)
    }

    #[must_use]
    pub const fn is_proto(&self) -> bool {
        matches!(self.language, LanguageKind::Proto | LanguageKind::TextProto)
    }
}

impl ShortFunctionStyle {
    #[must_use]
    pub const fn is_all(self) -> bool {
        self.empty && self.inline && self.other
    }
}

impl BreakBinaryOperationsOptions {
    #[must_use]
    pub fn find_rule_for_operator(&self, kind: Kind) -> Option<&BinaryOperationBreakRule> {
        self.per_operator.iter().find(|rule| {
            rule.operators.contains(&kind)
                || (kind == Kind::Greater && rule.operators.contains(&Kind::Greatergreater))
        })
    }

    #[must_use]
    pub fn style_for_operator(&self, kind: Kind) -> BreakBinaryOperationsStyle {
        self.find_rule_for_operator(kind)
            .map_or(self.default, |rule| rule.style)
    }

    #[must_use]
    pub fn min_chain_length_for_operator(&self, kind: Kind) -> u32 {
        self.find_rule_for_operator(kind)
            .map_or(0, |rule| rule.min_chain_length)
    }
}
