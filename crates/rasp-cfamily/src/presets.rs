/*! Predefined styles, ported from `clang/lib/Format/Format.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use crate::kinds::Prec;
use crate::style::{
    AlignConsecutiveStyle, ArrayInitializerAlignmentStyle, AttributeBreakingStyle,
    BinPackArgumentsStyle, BinPackParametersStyle, BinPackStyle, BinaryOperatorStyle,
    BitFieldColonSpacingStyle, BraceBreakingStyle, BraceWrapping,
    BraceWrappingAfterControlStatementStyle, BracedListStyle, BreakBeforeConceptDeclarationsStyle,
    BreakBeforeInlineASMColonStyle, BreakBeforeNoexceptSpecifierStyle, BreakBeforeReturnTypeStyle,
    BreakBinaryOperationsOptions, BreakConstructorInitializersStyle, BreakInheritanceListStyle,
    BreakTemplateDeclarationsStyle, DAGArgStyle, DefinitionReturnTypeBreakingStyle,
    EmptyLineAfterAccessModifierStyle, EmptyLineBeforeAccessModifierStyle, EnumTrailingCommaStyle,
    EscapedNewlineAlignmentStyle, FormatStyle, IncludeBlocksStyle, IncludeCategory,
    IndentExternBlockStyle, IndentGotoLabelStyle, IntegerLiteralSeparatorStyle,
    JavaScriptQuoteStyle, KeepEmptyLinesStyle, LambdaBodyIndentationKind, LanguageKind,
    LanguageStandard, LineEndingStyle, MainIncludeCharDiscriminator, NamespaceIndentationKind,
    NumericLiteralCaseStyle, OperandAlignmentStyle, PPDirectiveIndentStyle, PackArgumentsStyle,
    PackConstructorInitializersStyle, PackParametersStyle, PointerAlignmentStyle,
    QualifierAlignmentStyle, RawStringFormat, ReferenceAlignmentStyle, ReflowCommentsStyle,
    RemoveParenthesesStyle, RequiresClausePositionStyle, RequiresExpressionIndentationKind,
    ReturnTypeBreakingStyle, SeparateDefinitionStyle, ShortBlockStyle,
    ShortCaseStatementsAlignmentStyle, ShortFunctionStyle, ShortIfStyle, ShortLambdaStyle,
    ShortRecordStyle, SortIncludesOptions, SortJavaStaticImportOptions,
    SortUsingDeclarationsOptions, SpaceAroundPointerQualifiersStyle, SpaceBeforeParensCustom,
    SpaceBeforeParensStyle, SpaceInEmptyBracesStyle, SpacesInAnglesStyle, SpacesInLineComment,
    SpacesInParensCustom, SpacesInParensStyle, TrailingCommaStyle, TrailingCommentsAlignmentKinds,
    TrailingCommentsAlignmentStyle, UseTabStyle, WrapNamespaceBodyWithEmptyLinesStyle,
};

const EMPTY_ONLY: ShortFunctionStyle = ShortFunctionStyle {
    empty: true,
    inline: false,
    other: false,
};
const EMPTY_AND_INLINE: ShortFunctionStyle = ShortFunctionStyle {
    empty: true,
    inline: true,
    other: false,
};
const ALL: ShortFunctionStyle = ShortFunctionStyle {
    empty: true,
    inline: true,
    other: true,
};

const SPACE_BEFORE_PARENS_CUSTOM: SpaceBeforeParensCustom = SpaceBeforeParensCustom {
    after_control_statements: false,
    after_foreach_macros: false,
    after_function_declaration_name: false,
    after_function_definition_name: false,
    after_if_macros: false,
    after_not: false,
    after_overloaded_operator: false,
    after_placement_operator: true,
    after_requires_in_clause: false,
    after_requires_in_expression: false,
    before_non_empty_parentheses: false,
};

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|&item| item.to_owned()).collect()
}

fn include_categories(items: &[(&str, i32)]) -> Vec<IncludeCategory> {
    items
        .iter()
        .map(|&(regex, priority)| IncludeCategory {
            regex: regex.to_owned(),
            priority,
            sort_priority: 0,
            regex_is_case_sensitive: false,
        })
        .collect()
}

fn raw_string_format(
    language: LanguageKind,
    delimiters: &[&str],
    enclosing_functions: &[&str],
    canonical_delimiter: &str,
) -> RawStringFormat {
    RawStringFormat {
        language,
        delimiters: strings(delimiters),
        enclosing_functions: strings(enclosing_functions),
        canonical_delimiter: canonical_delimiter.to_owned(),
        based_on_style: "google".to_owned(),
    }
}

fn split_empty_brace_wrapping() -> BraceWrapping {
    BraceWrapping {
        split_empty_function: true,
        split_empty_record: true,
        split_empty_namespace: true,
        ..BraceWrapping::default()
    }
}

pub fn expand_presets_brace_wrapping(style: &mut FormatStyle) {
    if style.break_before_braces == BraceBreakingStyle::Custom {
        return;
    }
    let mut wrapping = split_empty_brace_wrapping();
    match style.break_before_braces {
        BraceBreakingStyle::Linux => {
            wrapping.after_class = true;
            wrapping.after_function = true;
            wrapping.after_namespace = true;
        }
        BraceBreakingStyle::Mozilla => {
            wrapping.after_class = true;
            wrapping.after_enum = true;
            wrapping.after_function = true;
            wrapping.after_struct = true;
            wrapping.after_union = true;
            wrapping.after_extern_block = true;
            wrapping.split_empty_record = false;
        }
        BraceBreakingStyle::Stroustrup => {
            wrapping.after_function = true;
            wrapping.before_catch = true;
            wrapping.before_else = true;
        }
        BraceBreakingStyle::Allman | BraceBreakingStyle::Whitesmiths | BraceBreakingStyle::GNU => {
            let gnu = style.break_before_braces == BraceBreakingStyle::GNU;
            wrapping.after_case_label = true;
            wrapping.after_class = true;
            wrapping.after_control_statement = BraceWrappingAfterControlStatementStyle::Always;
            wrapping.after_enum = true;
            wrapping.after_function = true;
            wrapping.after_namespace = true;
            wrapping.after_objc_declaration = true;
            wrapping.after_struct = true;
            wrapping.after_union = style.break_before_braces != BraceBreakingStyle::Whitesmiths;
            wrapping.after_extern_block = true;
            wrapping.before_catch = true;
            wrapping.before_else = true;
            wrapping.before_lambda_body = true;
            wrapping.before_while = gnu;
            wrapping.indent_braces = gnu;
        }
        BraceBreakingStyle::WebKit => wrapping.after_function = true,
        BraceBreakingStyle::Attach | BraceBreakingStyle::Custom => {}
    }
    style.brace_wrapping = wrapping;
}

pub fn expand_presets_space_before_parens(style: &mut FormatStyle) {
    if style.space_before_parens == SpaceBeforeParensStyle::Custom {
        return;
    }
    let mut options = SPACE_BEFORE_PARENS_CUSTOM;
    match style.space_before_parens {
        SpaceBeforeParensStyle::ControlStatements => {
            options.after_control_statements = true;
            options.after_foreach_macros = true;
            options.after_if_macros = true;
        }
        SpaceBeforeParensStyle::ControlStatementsExceptControlMacros => {
            options.after_control_statements = true;
        }
        SpaceBeforeParensStyle::NonEmptyParentheses => options.before_non_empty_parentheses = true,
        SpaceBeforeParensStyle::Never
        | SpaceBeforeParensStyle::Always
        | SpaceBeforeParensStyle::Custom => {}
    }
    style.space_before_parens_options = options;
}

pub fn expand_presets_spaces_in_parens(style: &mut FormatStyle) {
    if style.spaces_in_parens != SpacesInParensStyle::Custom {
        style.spaces_in_parens_options = SpacesInParensCustom::default();
    }
}

#[must_use]
pub fn llvm_style(language: LanguageKind) -> FormatStyle {
    let mut style = FormatStyle {
        language,
        ..FormatStyle::default()
    };
    style.access_modifier_offset = -2;
    style.align_after_open_bracket = true;
    style.align_array_of_structures = ArrayInitializerAlignmentStyle::None;
    style.align_consecutive_assignments = AlignConsecutiveStyle::default();
    style.align_consecutive_assignments.pad_operators = true;
    style.align_consecutive_bit_fields = AlignConsecutiveStyle::default();
    style.align_consecutive_declarations = AlignConsecutiveStyle::default();
    style
        .align_consecutive_declarations
        .align_function_declarations = true;
    style.align_consecutive_macros = AlignConsecutiveStyle::default();
    style.align_consecutive_short_case_statements = ShortCaseStatementsAlignmentStyle::default();
    style.align_consecutive_table_gen_breaking_dag_arg_colons = AlignConsecutiveStyle::default();
    style.align_consecutive_table_gen_cond_operator_colons = AlignConsecutiveStyle::default();
    style.align_consecutive_table_gen_definition_colons = AlignConsecutiveStyle::default();
    style.align_escaped_newlines = EscapedNewlineAlignmentStyle::Right;
    style.align_operands = OperandAlignmentStyle::Align;
    style.align_trailing_comments = TrailingCommentsAlignmentStyle::default();
    style.align_trailing_comments.kind = TrailingCommentsAlignmentKinds::Always;
    style.align_trailing_comments.over_empty_lines = 0;
    style.align_trailing_comments.align_pp_and_not_pp = true;
    style.allow_all_arguments_on_next_line = true;
    style.allow_all_parameters_of_declaration_on_next_line = true;
    style.allow_break_before_noexcept_specifier = BreakBeforeNoexceptSpecifierStyle::Never;
    style.allow_break_before_qt_property = false;
    style.allow_short_blocks_on_a_single_line = ShortBlockStyle::Never;
    style.allow_short_case_expression_on_a_single_line = true;
    style.allow_short_case_labels_on_a_single_line = false;
    style.allow_short_compound_requirement_on_a_single_line = true;
    style.allow_short_enums_on_a_single_line = true;
    style.allow_short_functions_on_a_single_line = ALL;
    style.allow_short_if_statements_on_a_single_line = ShortIfStyle::Never;
    style.allow_short_lambdas_on_a_single_line = ShortLambdaStyle::All;
    style.allow_short_loops_on_a_single_line = false;
    style.allow_short_namespaces_on_a_single_line = false;
    style.allow_short_record_on_a_single_line = ShortRecordStyle::EmptyAndAttached;
    style.always_break_after_definition_return_type = DefinitionReturnTypeBreakingStyle::None;
    style.always_break_before_multiline_strings = false;
    style.attribute_macros = strings(&["__capability"]);
    style.bin_pack_long_braced_list = true;
    style.bit_field_colon_spacing = BitFieldColonSpacingStyle::Both;
    style.braced_initializer_indent_width = -1;
    style.brace_wrapping = split_empty_brace_wrapping();
    style.break_adjacent_string_literals = true;
    style.break_after_attributes = AttributeBreakingStyle::Leave;
    style.break_after_java_field_annotations = false;
    style.break_after_open_bracket_braced_list = false;
    style.break_after_open_bracket_function = false;
    style.break_after_open_bracket_if = false;
    style.break_after_open_bracket_loop = false;
    style.break_after_open_bracket_switch = false;
    style.break_after_return_type = ReturnTypeBreakingStyle::None;
    style.break_arrays = true;
    style.break_before_binary_operators = BinaryOperatorStyle::None;
    style.break_before_braces = BraceBreakingStyle::Attach;
    style.break_before_close_bracket_braced_list = false;
    style.break_before_close_bracket_function = false;
    style.break_before_close_bracket_if = false;
    style.break_before_close_bracket_loop = false;
    style.break_before_close_bracket_switch = false;
    style.break_before_concept_declarations = BreakBeforeConceptDeclarationsStyle::Always;
    style.break_before_inline_asm_colon = BreakBeforeInlineASMColonStyle::OnlyMultiline;
    style.break_before_return_type = BreakBeforeReturnTypeStyle::None;
    style.break_before_template_closer = false;
    style.break_before_ternary_operators = true;
    style.break_binary_operations = BreakBinaryOperationsOptions::default();
    style.break_constructor_initializers = BreakConstructorInitializersStyle::BeforeColon;
    style.break_function_declaration_parameters = false;
    style.break_function_definition_parameters = false;
    style.break_inheritance_list = BreakInheritanceListStyle::BeforeColon;
    style.break_string_literals = true;
    style.break_template_declarations = BreakTemplateDeclarationsStyle::MultiLine;
    style.column_limit = 80;
    "^ IWYU pragma:".clone_into(&mut style.comment_pragmas);
    style.compact_namespaces = false;
    style.constructor_initializer_indent_width = 4;
    style.continuation_indent_width = 4;
    style.cpp11_braced_list_style = BracedListStyle::AlignFirstComment;
    style.derive_pointer_alignment = false;
    style.disable_format = false;
    style.empty_line_after_access_modifier = EmptyLineAfterAccessModifierStyle::Never;
    style.empty_line_before_access_modifier = EmptyLineBeforeAccessModifierStyle::LogicalBlock;
    style.enum_trailing_comma = EnumTrailingCommaStyle::Leave;
    style.experimental_auto_detect_bin_packing = false;
    style.fix_namespace_comments = true;
    style.for_each_macros = strings(&["foreach", "Q_FOREACH", "BOOST_FOREACH"]);
    style.if_macros = strings(&["KJ_IF_MAYBE"]);
    style.include_style.include_blocks = IncludeBlocksStyle::Preserve;
    style.include_style.include_categories = include_categories(&[
        ("^\"(llvm|llvm-c|clang|clang-c)/", 2),
        ("^(<|\"(gtest|gmock|isl|json)/)", 3),
        (".*", 1),
    ]);
    "(Test)?$".clone_into(&mut style.include_style.include_is_main_regex);
    style.include_style.main_include_char = MainIncludeCharDiscriminator::Quote;
    style.indent_access_modifiers = false;
    style.indent_case_blocks = false;
    style.indent_case_labels = false;
    style.indent_export_block = true;
    style.indent_extern_block = IndentExternBlockStyle::AfterExternBlock;
    style.indent_goto_labels = IndentGotoLabelStyle::OuterIndent;
    style.indent_pp_directives = PPDirectiveIndentStyle::None;
    style.indent_requires_clause = true;
    style.indent_width = 2;
    style.indent_wrapped_function_names = false;
    style.insert_braces = false;
    style.insert_newline_at_eof = false;
    style.insert_trailing_commas = TrailingCommaStyle::None;
    style.integer_literal_separator = IntegerLiteralSeparatorStyle::default();
    style.java_script_quotes = JavaScriptQuoteStyle::Leave;
    style.java_script_wrap_imports = true;
    style.keep_empty_lines = KeepEmptyLinesStyle {
        at_end_of_file: false,
        at_start_of_block: true,
        at_start_of_file: true,
    };
    style.keep_form_feed = false;
    style.lambda_body_indentation = LambdaBodyIndentationKind::Signature;
    style.line_ending = LineEndingStyle::DeriveLF;
    style.max_empty_lines_to_keep = 1;
    style.namespace_indentation = NamespaceIndentationKind::None;
    style.numeric_literal_case = NumericLiteralCaseStyle::default();
    style.objc_bin_pack_protocol_list = BinPackStyle::Auto;
    style.objc_block_indent_width = 2;
    style.objc_break_before_nested_block_param = true;
    style.objc_space_after_method_declaration_prefix = true;
    style.objc_space_after_property = false;
    style.objc_space_before_protocol_list = true;
    style.pack_arguments = PackArgumentsStyle {
        bin_pack: BinPackArgumentsStyle::BinPack,
        break_after: 0,
    };
    style.pack_constructor_initializers = PackConstructorInitializersStyle::BinPack;
    style.pack_parameters = PackParametersStyle {
        bin_pack: BinPackParametersStyle::BinPack,
        break_after: 0,
    };
    style.pointer_alignment = PointerAlignmentStyle::Right;
    style.pp_indent_width = -1;
    style.qualifier_alignment = QualifierAlignmentStyle::Leave;
    style.reference_alignment = ReferenceAlignmentStyle::Pointer;
    style.reflow_comments = ReflowCommentsStyle::Always;
    style.remove_braces_llvm = false;
    style.remove_empty_lines_in_unwrapped_lines = false;
    style.remove_parentheses = RemoveParenthesesStyle::Leave;
    style.may_be_c = false;
    style.remove_semicolon = false;
    style.requires_clause_position = RequiresClausePositionStyle::OwnLine;
    style.requires_expression_indentation = RequiresExpressionIndentationKind::OuterScope;
    style.separate_definition_blocks = SeparateDefinitionStyle::Leave;
    style.short_namespace_lines = 1;
    style.skip_macro_definition_body = false;
    style.sort_includes = SortIncludesOptions {
        enabled: true,
        ignore_case: false,
        ignore_extension: false,
    };
    style.sort_java_static_import = SortJavaStaticImportOptions::Before;
    style.sort_using_declarations = SortUsingDeclarationsOptions::LexicographicNumeric;
    style.space_after_cstyle_cast = false;
    style.space_after_logical_not = false;
    style.space_after_operator_keyword = false;
    style.space_after_template_keyword = true;
    style.space_around_pointer_qualifiers = SpaceAroundPointerQualifiersStyle::Default;
    style.space_before_assignment_operators = true;
    style.space_before_case_colon = false;
    style.space_before_cpp11_braced_list = false;
    style.space_before_ctor_initializer_colon = true;
    style.space_before_enum_underlying_type_colon = true;
    style.space_before_inheritance_colon = true;
    style.space_before_json_colon = false;
    style.space_before_parens = SpaceBeforeParensStyle::ControlStatements;
    style.space_before_parens_options = SPACE_BEFORE_PARENS_CUSTOM;
    style.space_before_parens_options.after_control_statements = true;
    style.space_before_parens_options.after_foreach_macros = true;
    style.space_before_parens_options.after_if_macros = true;
    style.space_before_range_based_for_loop_colon = true;
    style.space_before_square_brackets = false;
    style.space_in_empty_braces = SpaceInEmptyBracesStyle::Never;
    style.spaces_before_trailing_comments = 1;
    style.spaces_in_angles = SpacesInAnglesStyle::Never;
    style.spaces_in_container_literals = true;
    style.spaces_in_line_comment_prefix = SpacesInLineComment {
        minimum: 1,
        maximum: u32::MAX,
    };
    style.spaces_in_parens = SpacesInParensStyle::Never;
    style.spaces_in_square_brackets = false;
    style.standard = LanguageStandard::Latest;
    style.statement_attribute_like_macros = strings(&["Q_EMIT"]);
    style.statement_macros = strings(&["Q_UNUSED", "QT_REQUIRE_VERSION"]);
    style.table_gen_breaking_dag_arg_operators = Vec::new();
    style.table_gen_break_inside_dag_arg = DAGArgStyle::DontBreak;
    style.tab_width = 8;
    style.use_tab = UseTabStyle::Never;
    style.verilog_break_between_instance_ports = true;
    style.whitespace_sensitive_macros = strings(&[
        "BOOST_PP_STRINGIZE",
        "CF_SWIFT_NAME",
        "NS_SWIFT_NAME",
        "PP_STRINGIZE",
        "STRINGIZE",
    ]);
    style.wrap_namespace_body_with_empty_lines = WrapNamespaceBodyWithEmptyLinesStyle::Leave;

    style.penalty_break_assignment = Prec::Assignment as u32;
    style.penalty_break_before_first_call_parameter = 19;
    style.penalty_break_before_member_access = 150;
    style.penalty_break_comment = 300;
    style.penalty_break_first_less_less = 120;
    style.penalty_break_open_parenthesis = 0;
    style.penalty_break_scope_resolution = 500;
    style.penalty_break_string = 1000;
    style.penalty_break_template_declaration = Prec::Relational as u32;
    style.penalty_excess_character = 1_000_000;
    style.penalty_indented_whitespace = 0;
    style.penalty_return_type_on_its_own_line = 60;
    match language {
        LanguageKind::TableGen => {
            style.spaces_in_container_literals = false;
        }
        LanguageKind::Json => {
            style.column_limit = 0;
        }
        LanguageKind::Verilog => {
            style.indent_case_labels = true;
            style.spaces_in_container_literals = false;
        }
        _ => {}
    }

    style
}

#[must_use]
pub fn google_style(language: LanguageKind) -> FormatStyle {
    if language == LanguageKind::TextProto {
        let mut style = google_style(LanguageKind::Proto);
        style.language = LanguageKind::TextProto;
        return style;
    }

    let mut style = llvm_style(language);

    style.access_modifier_offset = -1;
    style.align_escaped_newlines = EscapedNewlineAlignmentStyle::Left;
    style.allow_short_if_statements_on_a_single_line = ShortIfStyle::WithoutElse;
    style.allow_short_loops_on_a_single_line = true;
    style.always_break_before_multiline_strings = true;
    style.attribute_macros.extend(strings(&[
        "absl_nonnull",
        "absl_nullable",
        "absl_nullability_unknown",
    ]));
    style.break_template_declarations = BreakTemplateDeclarationsStyle::Yes;
    style.include_style.include_blocks = IncludeBlocksStyle::Regroup;
    style.include_style.include_categories = include_categories(&[
        ("^<ext/.*\\.h>", 2),
        ("^<.*\\.h>", 1),
        ("^<.*", 2),
        (".*", 3),
    ]);
    "([-_](test|unittest))?$".clone_into(&mut style.include_style.include_is_main_regex);
    style.indent_case_labels = true;
    style.keep_empty_lines.at_start_of_block = false;
    style.objc_bin_pack_protocol_list = BinPackStyle::Never;
    style.objc_space_after_property = false;
    style.objc_space_before_protocol_list = true;
    style.pack_constructor_initializers = PackConstructorInitializersStyle::NextLine;
    style.pointer_alignment = PointerAlignmentStyle::Left;
    style.raw_string_formats = vec![
        raw_string_format(
            LanguageKind::Cpp,
            &["cc", "CC", "cpp", "Cpp", "CPP", "c++", "C++"],
            &[],
            "",
        ),
        raw_string_format(
            LanguageKind::TextProto,
            &["pb", "PB", "proto", "PROTO"],
            &[
                "EqualsProto",
                "EquivToProto",
                "PARSE_PARTIAL_TEXT_PROTO",
                "PARSE_TEST_PROTO",
                "PARSE_TEXT_PROTO",
                "ParseTextOrDie",
                "ParseTextProtoOrDie",
                "ParseTestProto",
                "ParsePartialTestProto",
            ],
            "pb",
        ),
    ];

    style.spaces_before_trailing_comments = 2;
    style.standard = LanguageStandard::Auto;

    style.penalty_break_before_first_call_parameter = 1;
    style.penalty_return_type_on_its_own_line = 200;

    if language == LanguageKind::Java {
        style.align_after_open_bracket = false;
        style.align_operands = OperandAlignmentStyle::DontAlign;
        style.align_trailing_comments = TrailingCommentsAlignmentStyle::default();
        style.align_trailing_comments.kind = TrailingCommentsAlignmentKinds::Never;
        style.allow_short_functions_on_a_single_line = EMPTY_ONLY;
        style.allow_short_if_statements_on_a_single_line = ShortIfStyle::Never;
        style.always_break_before_multiline_strings = false;
        style.break_before_binary_operators = BinaryOperatorStyle::NonAssignment;
        style.column_limit = 100;
        style.space_after_cstyle_cast = true;
        style.spaces_before_trailing_comments = 1;
    } else if language == LanguageKind::JavaScript {
        style.break_after_open_bracket_braced_list = true;
        style.break_after_open_bracket_function = true;
        style.break_after_open_bracket_if = true;
        style.align_operands = OperandAlignmentStyle::DontAlign;
        style.allow_short_functions_on_a_single_line = EMPTY_ONLY;
        style.allow_short_lambdas_on_a_single_line = ShortLambdaStyle::Empty;
        style.always_break_before_multiline_strings = false;
        style.break_before_ternary_operators = false;
        "(taze:|^/[ \t]*<|tslint:|@see)".clone_into(&mut style.comment_pragmas);
        style.java_script_quotes = JavaScriptQuoteStyle::Single;
        style.java_script_wrap_imports = false;
        style.max_empty_lines_to_keep = 3;
        style.namespace_indentation = NamespaceIndentationKind::All;
        style.spaces_in_container_literals = false;
    } else if language == LanguageKind::Proto {
        style.allow_short_functions_on_a_single_line = EMPTY_ONLY;
        style.always_break_before_multiline_strings = false;
        style.break_string_literals = false;
        style.cpp11_braced_list_style = BracedListStyle::Block;
        style.spaces_in_container_literals = false;
    } else if language == LanguageKind::ObjC {
        style.always_break_before_multiline_strings = false;
        style.column_limit = 100;
        style.derive_pointer_alignment = true;
        style.include_style.include_blocks = IncludeBlocksStyle::Preserve;
    } else if language == LanguageKind::CSharp {
        style.allow_short_functions_on_a_single_line = EMPTY_ONLY;
        style.allow_short_if_statements_on_a_single_line = ShortIfStyle::Never;
        style.break_string_literals = false;
        style.column_limit = 100;
        style.namespace_indentation = NamespaceIndentationKind::All;
    }

    style
}

#[must_use]
pub fn chromium_style(language: LanguageKind) -> FormatStyle {
    let mut style = google_style(language);
    style.include_style.include_blocks = IncludeBlocksStyle::Preserve;

    if language == LanguageKind::Java {
        style.allow_short_if_statements_on_a_single_line = ShortIfStyle::WithoutElse;
        style.break_after_java_field_annotations = true;
        style.continuation_indent_width = 8;
        style.indent_width = 4;
        style.java_import_groups = strings(&[
            "android",
            "androidx",
            "com",
            "dalvik",
            "junit",
            "org",
            "com.google.android.apps.chrome",
            "org.chromium",
            "java",
            "javax",
        ]);
    } else if language == LanguageKind::JavaScript {
        style.allow_short_if_statements_on_a_single_line = ShortIfStyle::Never;
        style.allow_short_loops_on_a_single_line = false;
    } else {
        style.allow_all_parameters_of_declaration_on_next_line = false;
        style.allow_short_functions_on_a_single_line = EMPTY_AND_INLINE;
        style.allow_short_if_statements_on_a_single_line = ShortIfStyle::Never;
        style.allow_short_loops_on_a_single_line = false;
        style.pack_parameters.bin_pack = BinPackParametersStyle::OnePerLine;
        style.derive_pointer_alignment = false;
        if language == LanguageKind::ObjC {
            style.column_limit = 80;
        }
    }
    style
}

#[must_use]
pub fn mozilla_style() -> FormatStyle {
    let mut style = llvm_style(LanguageKind::Cpp);
    style.allow_all_parameters_of_declaration_on_next_line = false;
    style.allow_short_functions_on_a_single_line = EMPTY_AND_INLINE;
    style.always_break_after_definition_return_type = DefinitionReturnTypeBreakingStyle::TopLevel;
    style.pack_arguments.bin_pack = BinPackArgumentsStyle::OnePerLine;
    style.pack_parameters.bin_pack = BinPackParametersStyle::OnePerLine;
    style.break_after_return_type = ReturnTypeBreakingStyle::TopLevel;
    style.break_before_braces = BraceBreakingStyle::Mozilla;
    style.break_constructor_initializers = BreakConstructorInitializersStyle::BeforeComma;
    style.break_inheritance_list = BreakInheritanceListStyle::BeforeComma;
    style.break_template_declarations = BreakTemplateDeclarationsStyle::Yes;
    style.constructor_initializer_indent_width = 2;
    style.continuation_indent_width = 2;
    style.cpp11_braced_list_style = BracedListStyle::Block;
    style.fix_namespace_comments = false;
    style.indent_case_labels = true;
    style.objc_space_after_property = true;
    style.objc_space_before_protocol_list = false;
    style.penalty_return_type_on_its_own_line = 200;
    style.pointer_alignment = PointerAlignmentStyle::Left;
    style.space_after_template_keyword = false;
    style
}

#[must_use]
pub fn webkit_style() -> FormatStyle {
    let mut style = llvm_style(LanguageKind::Cpp);
    style.access_modifier_offset = -4;
    style.align_after_open_bracket = false;
    style.align_operands = OperandAlignmentStyle::DontAlign;
    style.align_trailing_comments = TrailingCommentsAlignmentStyle::default();
    style.align_trailing_comments.kind = TrailingCommentsAlignmentKinds::Never;
    style.allow_short_blocks_on_a_single_line = ShortBlockStyle::Empty;
    style.break_before_binary_operators = BinaryOperatorStyle::All;
    style.break_before_braces = BraceBreakingStyle::WebKit;
    style.break_constructor_initializers = BreakConstructorInitializersStyle::BeforeComma;
    style.column_limit = 0;
    style.cpp11_braced_list_style = BracedListStyle::Block;
    style.fix_namespace_comments = false;
    style.indent_width = 4;
    style.namespace_indentation = NamespaceIndentationKind::Inner;
    style.objc_block_indent_width = 4;
    style.objc_space_after_property = true;
    style.pointer_alignment = PointerAlignmentStyle::Left;
    style.space_before_cpp11_braced_list = true;
    style.space_in_empty_braces = SpaceInEmptyBracesStyle::Always;
    style
}

#[must_use]
pub fn gnu_style() -> FormatStyle {
    let mut style = llvm_style(LanguageKind::Cpp);
    style.always_break_after_definition_return_type = DefinitionReturnTypeBreakingStyle::All;
    style.break_after_return_type = ReturnTypeBreakingStyle::AllDefinitions;
    style.break_before_binary_operators = BinaryOperatorStyle::All;
    style.break_before_braces = BraceBreakingStyle::GNU;
    style.break_before_ternary_operators = true;
    style.column_limit = 79;
    style.cpp11_braced_list_style = BracedListStyle::Block;
    style.fix_namespace_comments = false;
    style.keep_form_feed = true;
    style.space_before_parens = SpaceBeforeParensStyle::Always;
    style
}

#[must_use]
pub fn microsoft_style(language: LanguageKind) -> FormatStyle {
    let mut style = llvm_style(language);
    style.column_limit = 120;
    style.tab_width = 4;
    style.indent_width = 4;
    style.use_tab = UseTabStyle::Never;
    style.break_before_braces = BraceBreakingStyle::Custom;
    style.brace_wrapping.after_class = true;
    style.brace_wrapping.after_control_statement = BraceWrappingAfterControlStatementStyle::Always;
    style.brace_wrapping.after_enum = true;
    style.brace_wrapping.after_function = true;
    style.brace_wrapping.after_namespace = true;
    style.brace_wrapping.after_objc_declaration = true;
    style.brace_wrapping.after_struct = true;
    style.brace_wrapping.after_extern_block = true;
    style.brace_wrapping.before_catch = true;
    style.brace_wrapping.before_else = true;
    style.brace_wrapping.before_while = false;
    style.penalty_return_type_on_its_own_line = 1000;
    style.allow_short_enums_on_a_single_line = false;
    style.allow_short_functions_on_a_single_line = ShortFunctionStyle::default();
    style.allow_short_case_labels_on_a_single_line = false;
    style.allow_short_if_statements_on_a_single_line = ShortIfStyle::Never;
    style.allow_short_loops_on_a_single_line = false;
    style.always_break_after_definition_return_type = DefinitionReturnTypeBreakingStyle::None;
    style.break_after_return_type = ReturnTypeBreakingStyle::None;
    style
}

#[must_use]
pub fn clang_format_style() -> FormatStyle {
    let mut style = llvm_style(LanguageKind::Cpp);
    style.insert_braces = true;
    style.insert_newline_at_eof = true;
    style.integer_literal_separator.decimal = 3;
    style.integer_literal_separator.decimal_min_digits_insert = 5;
    style.line_ending = LineEndingStyle::LF;
    style.remove_braces_llvm = true;
    style.remove_empty_lines_in_unwrapped_lines = true;
    style.remove_parentheses = RemoveParenthesesStyle::ReturnStatement;
    style.remove_semicolon = true;
    style
}

#[must_use]
pub fn no_style() -> FormatStyle {
    let mut style = llvm_style(LanguageKind::Cpp);
    style.disable_format = true;
    style.sort_includes = SortIncludesOptions::default();
    style.sort_using_declarations = SortUsingDeclarationsOptions::Never;
    style
}

const INHERIT: &str = "inheritparentconfig";

pub fn apply_predefined_style(name: &str, language: LanguageKind, style: &mut FormatStyle) -> bool {
    match name.to_ascii_lowercase().as_str() {
        "llvm" => *style = llvm_style(language),
        "chromium" => *style = chromium_style(language),
        "mozilla" => *style = mozilla_style(),
        "google" => *style = google_style(language),
        "webkit" => *style = webkit_style(),
        "gnu" => *style = gnu_style(),
        "microsoft" => *style = microsoft_style(language),
        "clang-format" => *style = clang_format_style(),
        "none" => *style = no_style(),
        INHERIT => "..".clone_into(&mut style.inherit_config),
        lower => {
            let path = lower
                .strip_prefix(INHERIT)
                .and_then(|rest| rest.strip_prefix('='))
                .filter(|path| !path.is_empty())
                .and_then(|path| name.get(name.len() - path.len()..));
            let Some(path) = path else { return false };
            path.clone_into(&mut style.inherit_config);
        }
    }
    style.language = language;
    true
}

#[must_use]
pub fn predefined_style(name: &str, language: LanguageKind) -> Option<FormatStyle> {
    let mut style = llvm_style(language);
    apply_predefined_style(name, language, &mut style).then_some(style)
}
