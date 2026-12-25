/*! How every style option is read and written, ported from `clang/lib/Format/Format.cpp` and
`clang/lib/Tooling/Inclusions/IncludeStyle.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use crate::presets::apply_predefined_style;
use crate::style::{
    AlignConsecutiveStyle, ArrayInitializerAlignmentStyle, AttributeBreakingStyle,
    BinPackArgumentsStyle, BinPackParametersStyle, BinPackStyle, BinaryOperationBreakRule,
    BinaryOperatorStyle, BitFieldColonSpacingStyle, BraceBreakingStyle, BraceWrapping,
    BraceWrappingAfterControlStatementStyle, BracedListStyle, BreakBeforeConceptDeclarationsStyle,
    BreakBeforeInlineASMColonStyle, BreakBeforeNoexceptSpecifierStyle, BreakBeforeReturnTypeStyle,
    BreakBinaryOperationsOptions, BreakBinaryOperationsStyle, BreakConstructorInitializersStyle,
    BreakInheritanceListStyle, BreakTemplateDeclarationsStyle, DAGArgStyle,
    DefinitionReturnTypeBreakingStyle, EmptyLineAfterAccessModifierStyle,
    EmptyLineBeforeAccessModifierStyle, EnumTrailingCommaStyle, EscapedNewlineAlignmentStyle,
    FormatStyle, IncludeBlocksStyle, IncludeCategory, IndentExternBlockStyle, IndentGotoLabelStyle,
    IntegerLiteralSeparatorStyle, JavaScriptQuoteStyle, KeepEmptyLinesStyle,
    LambdaBodyIndentationKind, LanguageKind, LanguageStandard, LineEndingStyle,
    MainIncludeCharDiscriminator, NamespaceIndentationKind, NumericLiteralCaseStyle,
    NumericLiteralComponentStyle, OperandAlignmentStyle, PPDirectiveIndentStyle,
    PackArgumentsStyle, PackConstructorInitializersStyle, PackParametersStyle,
    PointerAlignmentStyle, QualifierAlignmentStyle, RawStringFormat, ReferenceAlignmentStyle,
    ReflowCommentsStyle, RemoveParenthesesStyle, RequiresClausePositionStyle,
    RequiresExpressionIndentationKind, ReturnTypeBreakingStyle, SeparateDefinitionStyle,
    ShortBlockStyle, ShortCaseStatementsAlignmentStyle, ShortFunctionStyle, ShortIfStyle,
    ShortLambdaStyle, ShortRecordStyle, SortIncludesOptions, SortJavaStaticImportOptions,
    SortUsingDeclarationsOptions, SpaceAroundPointerQualifiersStyle, SpaceBeforeParensCustom,
    SpaceBeforeParensStyle, SpaceInEmptyBracesStyle, SpacesInAnglesStyle, SpacesInLineComment,
    SpacesInParensCustom, SpacesInParensStyle, TrailingCommaStyle, TrailingCommentsAlignmentKinds,
    TrailingCommentsAlignmentStyle, UseTabStyle, WrapNamespaceBodyWithEmptyLinesStyle,
};
use crate::yaml::{Io, Yaml, yamlize_enum, yamlize_enum_input};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BracketAlignmentStyle {
    Align,
    DontAlign,
    AlwaysBreak,
    BlockIndent,
    Ignore,
}

macro_rules! yaml_enum {
    ($type:ident { $($text:literal => $case:ident,)* }) => {
        impl Yaml for $type {
            fn yamlize(&mut self, io: &mut dyn Io) {
                yamlize_enum(self, io, &[$(($text, Self::$case)),*]);
            }
        }
    };
}

macro_rules! yaml_map {
    ($type:ident { $($key:literal => $field:ident,)* }) => {
        impl Yaml for $type {
            fn yamlize(&mut self, io: &mut dyn Io) {
                io.begin_mapping();
                $(io.map($key, &mut self.$field);)*
                io.end_mapping();
            }
        }
    };
}

macro_rules! yaml_enum_map {
    ($type:ident [ $($text:literal => $case:expr,)* ] { $($key:literal => $field:ident,)* }) => {
        impl Yaml for $type {
            fn yamlize(&mut self, io: &mut dyn Io) {
                if yamlize_enum_input(self, io, &[$(($text, $case)),*]) {
                    return;
                }
                io.begin_mapping();
                $(io.map($key, &mut self.$field);)*
                io.end_mapping();
            }
        }
    };
}

const fn consecutive(across_empty_lines: bool, across_comments: bool) -> AlignConsecutiveStyle {
    AlignConsecutiveStyle {
        enabled: true,
        across_empty_lines,
        across_comments,
        align_compound: false,
        align_function_declarations: true,
        align_function_pointers: false,
        enum_assignments: true,
        pad_operators: true,
    }
}

const fn binary_operations(default: BreakBinaryOperationsStyle) -> BreakBinaryOperationsOptions {
    BreakBinaryOperationsOptions {
        default,
        per_operator: Vec::new(),
    }
}

const fn short_function(empty: bool, inline: bool, other: bool) -> ShortFunctionStyle {
    ShortFunctionStyle {
        empty,
        inline,
        other,
    }
}

const fn sort_includes(enabled: bool, ignore_case: bool) -> SortIncludesOptions {
    SortIncludesOptions {
        enabled,
        ignore_case,
        ignore_extension: false,
    }
}

const fn trailing_comments(kind: TrailingCommentsAlignmentKinds) -> TrailingCommentsAlignmentStyle {
    TrailingCommentsAlignmentStyle {
        kind,
        over_empty_lines: 0,
        align_pp_and_not_pp: true,
    }
}

yaml_enum!(BreakBeforeNoexceptSpecifierStyle {
    "Never" => Never,
    "OnlyWithParen" => OnlyWithParen,
    "Always" => Always,
});

yaml_enum!(AttributeBreakingStyle {
    "Always" => Always,
    "Leave" => Leave,
    "LeaveAll" => LeaveAll,
    "Never" => Never,
});

yaml_enum!(ArrayInitializerAlignmentStyle {
    "None" => None,
    "Left" => Left,
    "Right" => Right,
});

yaml_enum!(BinaryOperatorStyle {
    "All" => All,
    "true" => All,
    "None" => None,
    "false" => None,
    "NonAssignment" => NonAssignment,
});

yaml_enum!(BinPackArgumentsStyle {
    "BinPack" => BinPack,
    "OnePerLine" => OnePerLine,
    "UseBreakAfter" => UseBreakAfter,
    "true" => BinPack,
    "false" => OnePerLine,
});

yaml_enum!(BinPackParametersStyle {
    "BinPack" => BinPack,
    "OnePerLine" => OnePerLine,
    "AlwaysOnePerLine" => AlwaysOnePerLine,
    "UseBreakAfter" => UseBreakAfter,
    "true" => BinPack,
    "false" => OnePerLine,
});

yaml_enum!(BinPackStyle {
    "Auto" => Auto,
    "Always" => Always,
    "Never" => Never,
});

yaml_enum!(BitFieldColonSpacingStyle {
    "Both" => Both,
    "None" => None,
    "Before" => Before,
    "After" => After,
});

yaml_enum!(BraceBreakingStyle {
    "Attach" => Attach,
    "Linux" => Linux,
    "Mozilla" => Mozilla,
    "Stroustrup" => Stroustrup,
    "Allman" => Allman,
    "Whitesmiths" => Whitesmiths,
    "GNU" => GNU,
    "WebKit" => WebKit,
    "Custom" => Custom,
});

yaml_enum!(BracketAlignmentStyle {
    "Align" => Align,
    "DontAlign" => DontAlign,
    "true" => Align,
    "false" => DontAlign,
    "AlwaysBreak" => AlwaysBreak,
    "BlockIndent" => BlockIndent,
});

yaml_enum!(BraceWrappingAfterControlStatementStyle {
    "Never" => Never,
    "MultiLine" => MultiLine,
    "Always" => Always,
    "false" => Never,
    "true" => Always,
});

yaml_enum!(BreakBeforeConceptDeclarationsStyle {
    "Never" => Never,
    "Allowed" => Allowed,
    "Always" => Always,
    "true" => Always,
    "false" => Allowed,
});

yaml_enum!(BreakBeforeInlineASMColonStyle {
    "Never" => Never,
    "OnlyMultiline" => OnlyMultiline,
    "Always" => Always,
});

yaml_enum!(BreakBinaryOperationsStyle {
    "Never" => Never,
    "OnePerLine" => OnePerLine,
    "RespectPrecedence" => RespectPrecedence,
});

yaml_enum!(BreakConstructorInitializersStyle {
    "BeforeColon" => BeforeColon,
    "BeforeComma" => BeforeComma,
    "AfterColon" => AfterColon,
    "AfterComma" => AfterComma,
});

yaml_enum!(BreakInheritanceListStyle {
    "BeforeColon" => BeforeColon,
    "BeforeComma" => BeforeComma,
    "AfterColon" => AfterColon,
    "AfterComma" => AfterComma,
});

yaml_enum!(BreakTemplateDeclarationsStyle {
    "Leave" => Leave,
    "No" => No,
    "MultiLine" => MultiLine,
    "Yes" => Yes,
    "false" => MultiLine,
    "true" => Yes,
});

yaml_enum!(BracedListStyle {
    "Block" => Block,
    "FunctionCall" => FunctionCall,
    "AlignFirstComment" => AlignFirstComment,
    "false" => Block,
    "true" => AlignFirstComment,
});

yaml_enum!(DAGArgStyle {
    "DontBreak" => DontBreak,
    "BreakElements" => BreakElements,
    "BreakAll" => BreakAll,
});

yaml_enum!(DefinitionReturnTypeBreakingStyle {
    "None" => None,
    "All" => All,
    "TopLevel" => TopLevel,
    "false" => None,
    "true" => All,
});

yaml_enum!(EscapedNewlineAlignmentStyle {
    "DontAlign" => DontAlign,
    "Left" => Left,
    "LeftWithLastLine" => LeftWithLastLine,
    "Right" => Right,
    "true" => Left,
    "false" => Right,
});

yaml_enum!(EmptyLineAfterAccessModifierStyle {
    "Never" => Never,
    "Leave" => Leave,
    "Always" => Always,
});

yaml_enum!(EmptyLineBeforeAccessModifierStyle {
    "Never" => Never,
    "Leave" => Leave,
    "LogicalBlock" => LogicalBlock,
    "Always" => Always,
});

yaml_enum!(EnumTrailingCommaStyle {
    "Leave" => Leave,
    "Insert" => Insert,
    "Remove" => Remove,
});

yaml_enum!(IndentExternBlockStyle {
    "AfterExternBlock" => AfterExternBlock,
    "Indent" => Indent,
    "NoIndent" => NoIndent,
    "true" => Indent,
    "false" => NoIndent,
});

yaml_enum!(JavaScriptQuoteStyle {
    "Leave" => Leave,
    "Single" => Single,
    "Double" => Double,
});

yaml_enum!(LanguageKind {
    "C" => C,
    "Cpp" => Cpp,
    "Java" => Java,
    "JavaScript" => JavaScript,
    "ObjC" => ObjC,
    "Proto" => Proto,
    "TableGen" => TableGen,
    "TextProto" => TextProto,
    "CSharp" => CSharp,
    "Json" => Json,
    "Verilog" => Verilog,
});

yaml_enum!(LanguageStandard {
    "c++03" => Cpp03,
    "C++03" => Cpp03,
    "Cpp03" => Cpp03,
    "c++11" => Cpp11,
    "C++11" => Cpp11,
    "c++14" => Cpp14,
    "c++17" => Cpp17,
    "c++20" => Cpp20,
    "c++23" => Cpp23,
    "c++26" => Cpp26,
    "Latest" => Latest,
    "Cpp11" => Latest,
    "Auto" => Auto,
});

yaml_enum!(LambdaBodyIndentationKind {
    "Signature" => Signature,
    "OuterScope" => OuterScope,
});

yaml_enum!(LineEndingStyle {
    "LF" => LF,
    "CRLF" => CRLF,
    "DeriveLF" => DeriveLF,
    "DeriveCRLF" => DeriveCRLF,
});

yaml_enum!(NamespaceIndentationKind {
    "None" => None,
    "Inner" => Inner,
    "All" => All,
});

yaml_enum!(NumericLiteralComponentStyle {
    "Leave" => Leave,
    "Upper" => Upper,
    "Lower" => Lower,
});

yaml_enum!(OperandAlignmentStyle {
    "DontAlign" => DontAlign,
    "Align" => Align,
    "AlignAfterOperator" => AlignAfterOperator,
    "true" => Align,
    "false" => DontAlign,
});

yaml_enum!(PackConstructorInitializersStyle {
    "Never" => Never,
    "BinPack" => BinPack,
    "CurrentLine" => CurrentLine,
    "NextLine" => NextLine,
    "NextLineOnly" => NextLineOnly,
});

yaml_enum!(PointerAlignmentStyle {
    "Middle" => Middle,
    "Left" => Left,
    "Right" => Right,
    "true" => Left,
    "false" => Right,
});

yaml_enum!(PPDirectiveIndentStyle {
    "None" => None,
    "AfterHash" => AfterHash,
    "BeforeHash" => BeforeHash,
    "Leave" => Leave,
});

yaml_enum!(QualifierAlignmentStyle {
    "Leave" => Leave,
    "Left" => Left,
    "Right" => Right,
    "Custom" => Custom,
});

yaml_enum!(ReflowCommentsStyle {
    "Never" => Never,
    "IndentOnly" => IndentOnly,
    "Always" => Always,
    "false" => Never,
    "true" => Always,
});

yaml_enum!(ReferenceAlignmentStyle {
    "Pointer" => Pointer,
    "Middle" => Middle,
    "Left" => Left,
    "Right" => Right,
});

yaml_enum!(RemoveParenthesesStyle {
    "Leave" => Leave,
    "MultipleParentheses" => MultipleParentheses,
    "ReturnStatement" => ReturnStatement,
});

yaml_enum!(RequiresClausePositionStyle {
    "OwnLine" => OwnLine,
    "OwnLineWithBrace" => OwnLineWithBrace,
    "WithPreceding" => WithPreceding,
    "WithFollowing" => WithFollowing,
    "SingleLine" => SingleLine,
});

yaml_enum!(RequiresExpressionIndentationKind {
    "Keyword" => Keyword,
    "OuterScope" => OuterScope,
});

yaml_enum!(ReturnTypeBreakingStyle {
    "None" => None,
    "Automatic" => Automatic,
    "ExceptShortType" => ExceptShortType,
    "All" => All,
    "TopLevel" => TopLevel,
    "TopLevelDefinitions" => TopLevelDefinitions,
    "AllDefinitions" => AllDefinitions,
});

yaml_enum!(BreakBeforeReturnTypeStyle {
    "None" => None,
    "All" => All,
    "TopLevel" => TopLevel,
    "AllDefinitions" => AllDefinitions,
    "TopLevelDefinitions" => TopLevelDefinitions,
});

yaml_enum!(SeparateDefinitionStyle {
    "Leave" => Leave,
    "Always" => Always,
    "Never" => Never,
});

yaml_enum!(ShortBlockStyle {
    "Never" => Never,
    "false" => Never,
    "Always" => Always,
    "true" => Always,
    "Empty" => Empty,
});

yaml_enum!(ShortIfStyle {
    "Never" => Never,
    "WithoutElse" => WithoutElse,
    "OnlyFirstIf" => OnlyFirstIf,
    "AllIfsAndElse" => AllIfsAndElse,
    "Always" => OnlyFirstIf,
    "false" => Never,
    "true" => WithoutElse,
});

yaml_enum!(ShortLambdaStyle {
    "None" => None,
    "false" => None,
    "Empty" => Empty,
    "Inline" => Inline,
    "All" => All,
    "true" => All,
});

yaml_enum!(ShortRecordStyle {
    "Never" => Never,
    "EmptyAndAttached" => EmptyAndAttached,
    "Empty" => Empty,
    "Always" => Always,
});

yaml_enum!(SortJavaStaticImportOptions {
    "Before" => Before,
    "After" => After,
});

yaml_enum!(SortUsingDeclarationsOptions {
    "Never" => Never,
    "Lexicographic" => Lexicographic,
    "LexicographicNumeric" => LexicographicNumeric,
    "false" => Never,
    "true" => LexicographicNumeric,
});

yaml_enum!(SpaceAroundPointerQualifiersStyle {
    "Default" => Default,
    "Before" => Before,
    "After" => After,
    "Both" => Both,
});

yaml_enum!(SpaceBeforeParensStyle {
    "Never" => Never,
    "ControlStatements" => ControlStatements,
    "ControlStatementsExceptControlMacros" => ControlStatementsExceptControlMacros,
    "NonEmptyParentheses" => NonEmptyParentheses,
    "Always" => Always,
    "Custom" => Custom,
    "false" => Never,
    "true" => ControlStatements,
    "ControlStatementsExceptForEachMacros" => ControlStatementsExceptControlMacros,
});

yaml_enum!(SpaceInEmptyBracesStyle {
    "Always" => Always,
    "Block" => Block,
    "Never" => Never,
});

yaml_enum!(SpacesInAnglesStyle {
    "Never" => Never,
    "Always" => Always,
    "Leave" => Leave,
    "false" => Never,
    "true" => Always,
});

yaml_enum!(SpacesInParensStyle {
    "Never" => Never,
    "Custom" => Custom,
});

yaml_enum!(TrailingCommaStyle {
    "None" => None,
    "Wrapped" => Wrapped,
});

yaml_enum!(TrailingCommentsAlignmentKinds {
    "Leave" => Leave,
    "Always" => Always,
    "Never" => Never,
});

yaml_enum!(UseTabStyle {
    "Never" => Never,
    "false" => Never,
    "Always" => Always,
    "true" => Always,
    "ForIndentation" => ForIndentation,
    "ForContinuationAndIndentation" => ForContinuationAndIndentation,
    "AlignWithSpaces" => AlignWithSpaces,
});

yaml_enum!(WrapNamespaceBodyWithEmptyLinesStyle {
    "Never" => Never,
    "Always" => Always,
    "Leave" => Leave,
});

yaml_enum!(IndentGotoLabelStyle {
    "NoIndent" => NoIndent,
    "OuterIndent" => OuterIndent,
    "InnerIndent" => InnerIndent,
    "HalfIndent" => HalfIndent,
    "false" => NoIndent,
    "true" => OuterIndent,
});

yaml_enum!(IncludeBlocksStyle {
    "Preserve" => Preserve,
    "Merge" => Merge,
    "Regroup" => Regroup,
});

yaml_enum!(MainIncludeCharDiscriminator {
    "Quote" => Quote,
    "AngleBracket" => AngleBracket,
    "Any" => Any,
});

yaml_map!(ShortCaseStatementsAlignmentStyle {
    "Enabled" => enabled,
    "AcrossEmptyLines" => across_empty_lines,
    "AcrossComments" => across_comments,
    "AlignCaseArrows" => align_case_arrows,
    "AlignCaseColons" => align_case_colons,
});

yaml_map!(BraceWrapping {
    "AfterCaseLabel" => after_case_label,
    "AfterClass" => after_class,
    "AfterControlStatement" => after_control_statement,
    "AfterEnum" => after_enum,
    "AfterExternBlock" => after_extern_block,
    "AfterFunction" => after_function,
    "AfterNamespace" => after_namespace,
    "AfterObjCDeclaration" => after_objc_declaration,
    "AfterStruct" => after_struct,
    "AfterUnion" => after_union,
    "BeforeCatch" => before_catch,
    "BeforeElse" => before_else,
    "BeforeLambdaBody" => before_lambda_body,
    "BeforeWhile" => before_while,
    "IndentBraces" => indent_braces,
    "SplitEmptyFunction" => split_empty_function,
    "SplitEmptyRecord" => split_empty_record,
    "SplitEmptyNamespace" => split_empty_namespace,
});

yaml_map!(IntegerLiteralSeparatorStyle {
    "Binary" => binary,
    "BinaryMinDigitsInsert" => binary_min_digits_insert,
    "BinaryMaxDigitsRemove" => binary_max_digits_remove,
    "Decimal" => decimal,
    "DecimalMinDigitsInsert" => decimal_min_digits_insert,
    "DecimalMaxDigitsRemove" => decimal_max_digits_remove,
    "Hex" => hex,
    "HexMinDigitsInsert" => hex_min_digits_insert,
    "HexMaxDigitsRemove" => hex_max_digits_remove,
    "BinaryMinDigits" => binary_min_digits_insert,
    "DecimalMinDigits" => decimal_min_digits_insert,
    "HexMinDigits" => hex_min_digits_insert,
});

yaml_map!(KeepEmptyLinesStyle {
    "AtEndOfFile" => at_end_of_file,
    "AtStartOfBlock" => at_start_of_block,
    "AtStartOfFile" => at_start_of_file,
});

yaml_map!(NumericLiteralCaseStyle {
    "ExponentLetter" => exponent_letter,
    "HexDigit" => hex_digit,
    "Prefix" => prefix,
    "Suffix" => suffix,
});

yaml_map!(PackParametersStyle {
    "BinPack" => bin_pack,
    "BreakAfter" => break_after,
});

yaml_map!(PackArgumentsStyle {
    "BinPack" => bin_pack,
    "BreakAfter" => break_after,
});

yaml_map!(IncludeCategory {
    "Regex" => regex,
    "Priority" => priority,
    "SortPriority" => sort_priority,
    "CaseSensitive" => regex_is_case_sensitive,
});

yaml_map!(RawStringFormat {
    "Language" => language,
    "Delimiters" => delimiters,
    "EnclosingFunctions" => enclosing_functions,
    "CanonicalDelimiter" => canonical_delimiter,
    "BasedOnStyle" => based_on_style,
});

yaml_map!(SpaceBeforeParensCustom {
    "AfterControlStatements" => after_control_statements,
    "AfterForeachMacros" => after_foreach_macros,
    "AfterFunctionDefinitionName" => after_function_definition_name,
    "AfterFunctionDeclarationName" => after_function_declaration_name,
    "AfterIfMacros" => after_if_macros,
    "AfterNot" => after_not,
    "AfterOverloadedOperator" => after_overloaded_operator,
    "AfterPlacementOperator" => after_placement_operator,
    "AfterRequiresInClause" => after_requires_in_clause,
    "AfterRequiresInExpression" => after_requires_in_expression,
    "BeforeNonEmptyParentheses" => before_non_empty_parentheses,
});

yaml_map!(SpacesInParensCustom {
    "ExceptDoubleParentheses" => except_double_parentheses,
    "InCStyleCasts" => in_cstyle_casts,
    "InConditionalStatements" => in_conditional_statements,
    "InEmptyParentheses" => in_empty_parentheses,
    "Other" => other,
});

yaml_enum_map!(AlignConsecutiveStyle [
"None" => Self::default(),
"Consecutive" => consecutive(false, false),
"AcrossEmptyLines" => consecutive(true, false),
"AcrossComments" => consecutive(false, true),
"AcrossEmptyLinesAndComments" => consecutive(true, true),
"true" => consecutive(false, false),
"false" => Self::default(),
] {
    "Enabled" => enabled,
    "AcrossEmptyLines" => across_empty_lines,
    "AcrossComments" => across_comments,
    "AlignCompound" => align_compound,
    "AlignFunctionDeclarations" => align_function_declarations,
    "AlignFunctionPointers" => align_function_pointers,
    "EnumAssignments" => enum_assignments,
    "PadOperators" => pad_operators,
});

yaml_enum_map!(BreakBinaryOperationsOptions [
"Never" => binary_operations(BreakBinaryOperationsStyle::Never),
"OnePerLine" => binary_operations(BreakBinaryOperationsStyle::OnePerLine),
"RespectPrecedence" => binary_operations(BreakBinaryOperationsStyle::RespectPrecedence),
] {
    "Default" => default,
    "PerOperator" => per_operator,
});

yaml_enum_map!(ShortFunctionStyle [
"None" => Self::default(),
"Empty" => short_function(true, false, false),
"Inline" => short_function(true, true, false),
"InlineOnly" => short_function(false, true, false),
"All" => short_function(true, true, true),
"true" => short_function(true, true, true),
"false" => Self::default(),
] {
    "Empty" => empty,
    "Inline" => inline,
    "Other" => other,
});

yaml_enum_map!(SortIncludesOptions [
"Never" => Self::default(),
"CaseInsensitive" => sort_includes(true, true),
"CaseSensitive" => sort_includes(true, false),
"false" => Self::default(),
"true" => sort_includes(true, false),
] {
    "Enabled" => enabled,
    "IgnoreCase" => ignore_case,
    "IgnoreExtension" => ignore_extension,
});

yaml_enum_map!(TrailingCommentsAlignmentStyle [
"Leave" => trailing_comments(TrailingCommentsAlignmentKinds::Leave),
"Always" => trailing_comments(TrailingCommentsAlignmentKinds::Always),
"Never" => trailing_comments(TrailingCommentsAlignmentKinds::Never),
"true" => trailing_comments(TrailingCommentsAlignmentKinds::Always),
"false" => trailing_comments(TrailingCommentsAlignmentKinds::Never),
] {
    "AlignPPAndNotPP" => align_pp_and_not_pp,
    "Kind" => kind,
    "OverEmptyLines" => over_empty_lines,
});

impl Yaml for BinaryOperationBreakRule {
    fn yamlize(&mut self, io: &mut dyn Io) {
        io.begin_mapping();
        io.map("Operators", &mut self.operators);
        if !io.outputting() {
            self.style = BreakBinaryOperationsStyle::OnePerLine;
        }
        io.map("Style", &mut self.style);
        io.map("MinChainLength", &mut self.min_chain_length);
        io.end_mapping();
    }
}

impl Yaml for SpacesInLineComment {
    fn yamlize(&mut self, io: &mut dyn Io) {
        let mut signed_maximum = self.maximum.cast_signed();
        io.begin_mapping();
        io.map("Minimum", &mut self.minimum);
        io.map("Maximum", &mut signed_maximum);
        self.maximum = signed_maximum.cast_unsigned();
        if self.maximum < u32::MAX {
            self.minimum = self.minimum.min(self.maximum);
        }
        io.end_mapping();
    }
}

#[derive(Debug, Clone, Copy)]
struct BracketBreaks {
    align: bool,
    after: bool,
    before: bool,
}

const fn set_bracket_breaks(style: &mut FormatStyle, breaks: BracketBreaks) {
    style.align_after_open_bracket = breaks.align;
    style.break_after_open_bracket_braced_list = breaks.after;
    style.break_after_open_bracket_function = breaks.after;
    style.break_after_open_bracket_if = breaks.after;
    style.break_after_open_bracket_loop = false;
    style.break_after_open_bracket_switch = false;
    style.break_before_close_bracket_braced_list = breaks.before;
    style.break_before_close_bracket_function = breaks.before;
    style.break_before_close_bracket_if = breaks.before;
    style.break_before_close_bracket_loop = false;
    style.break_before_close_bracket_switch = false;
}

fn read_bracket_alignment(style: &mut FormatStyle, io: &mut dyn Io, based_on: &str) {
    let mut alignment = BracketAlignmentStyle::Ignore;
    if is_google_or_chromium(based_on) {
        let language = if style.language == LanguageKind::None {
            io.context_language()
        } else {
            style.language
        };
        match language {
            LanguageKind::JavaScript => alignment = BracketAlignmentStyle::AlwaysBreak,
            LanguageKind::Java => alignment = BracketAlignmentStyle::DontAlign,
            _ => {}
        }
    } else if based_on.eq_ignore_ascii_case("webkit") {
        alignment = BracketAlignmentStyle::DontAlign;
    }
    io.map("AlignAfterOpenBracket", &mut alignment);
    let (align, after, before) = match alignment {
        BracketAlignmentStyle::DontAlign => (false, false, false),
        BracketAlignmentStyle::BlockIndent => (true, true, true),
        BracketAlignmentStyle::AlwaysBreak => (true, true, false),
        BracketAlignmentStyle::Align => (true, false, false),
        BracketAlignmentStyle::Ignore => return,
    };
    set_bracket_breaks(
        style,
        BracketBreaks {
            align,
            after,
            before,
        },
    );
}

const fn is_google_or_chromium(based_on: &str) -> bool {
    based_on.eq_ignore_ascii_case("google") || based_on.eq_ignore_ascii_case("chromium")
}

struct LegacyOptions {
    on_next_line: bool,
    break_before_inheritance_comma: bool,
    break_constructor_initializers_before_comma: bool,
    on_current_line: bool,
    derive_line_ending: bool,
    space_in_empty_block: bool,
    space_in_empty_parentheses: bool,
    spaces_in_conditional_statement: bool,
    spaces_in_cstyle_cast_parentheses: bool,
    spaces_in_parentheses: bool,
    use_crlf: bool,
}

impl LegacyOptions {
    const fn new(is_google_or_chromium: bool) -> Self {
        Self {
            on_next_line: true,
            break_before_inheritance_comma: false,
            break_constructor_initializers_before_comma: false,
            on_current_line: is_google_or_chromium,
            derive_line_ending: true,
            space_in_empty_block: false,
            space_in_empty_parentheses: false,
            spaces_in_conditional_statement: false,
            spaces_in_cstyle_cast_parentheses: false,
            spaces_in_parentheses: false,
            use_crlf: false,
        }
    }
}

fn read_legacy_options(style: &mut FormatStyle, io: &mut dyn Io, legacy: &mut LegacyOptions) {
    io.map(
        "AlignEscapedNewlinesLeft",
        &mut style.align_escaped_newlines,
    );
    io.map(
        "AllowAllConstructorInitializersOnNextLine",
        &mut legacy.on_next_line,
    );
    io.map(
        "AlwaysBreakAfterReturnType",
        &mut style.break_after_return_type,
    );
    io.map(
        "AlwaysBreakTemplateDeclarations",
        &mut style.break_template_declarations,
    );
    io.map("BinPackArguments", &mut style.pack_arguments.bin_pack);
    io.map("BinPackParameters", &mut style.pack_parameters.bin_pack);
    io.map(
        "BreakBeforeInheritanceComma",
        &mut legacy.break_before_inheritance_comma,
    );
    io.map(
        "BreakConstructorInitializersBeforeComma",
        &mut legacy.break_constructor_initializers_before_comma,
    );
    io.map(
        "ConstructorInitializerAllOnOneLineOrOnePerLine",
        &mut legacy.on_current_line,
    );
    io.map("DeriveLineEnding", &mut legacy.derive_line_ending);
    io.map("DerivePointerBinding", &mut style.derive_pointer_alignment);
    io.map(
        "KeepEmptyLinesAtEOF",
        &mut style.keep_empty_lines.at_end_of_file,
    );
    io.map(
        "KeepEmptyLinesAtTheStartOfBlocks",
        &mut style.keep_empty_lines.at_start_of_block,
    );
    io.map(
        "IndentFunctionDeclarationAfterType",
        &mut style.indent_wrapped_function_names,
    );
    io.map("IndentRequires", &mut style.indent_requires_clause);
    io.map("PointerBindsToType", &mut style.pointer_alignment);
    io.map(
        "SpaceAfterControlStatementKeyword",
        &mut style.space_before_parens,
    );
    io.map("SpaceInEmptyBlock", &mut legacy.space_in_empty_block);
    io.map(
        "SpaceInEmptyParentheses",
        &mut legacy.space_in_empty_parentheses,
    );
    io.map(
        "SpacesInConditionalStatement",
        &mut legacy.spaces_in_conditional_statement,
    );
    io.map(
        "SpacesInCStyleCastParentheses",
        &mut legacy.spaces_in_cstyle_cast_parentheses,
    );
    io.map("SpacesInParentheses", &mut legacy.spaces_in_parentheses);
    io.map("UseCRLF", &mut legacy.use_crlf);
}

fn map_options(style: &mut FormatStyle, io: &mut dyn Io) {
    io.map("AccessModifierOffset", &mut style.access_modifier_offset);
    io.map(
        "AlignArrayOfStructures",
        &mut style.align_array_of_structures,
    );
    io.map(
        "AlignConsecutiveAssignments",
        &mut style.align_consecutive_assignments,
    );
    io.map(
        "AlignConsecutiveBitFields",
        &mut style.align_consecutive_bit_fields,
    );
    io.map(
        "AlignConsecutiveDeclarations",
        &mut style.align_consecutive_declarations,
    );
    io.map(
        "AlignConsecutiveMacros",
        &mut style.align_consecutive_macros,
    );
    io.map(
        "AlignConsecutiveShortCaseStatements",
        &mut style.align_consecutive_short_case_statements,
    );
    io.map(
        "AlignConsecutiveTableGenBreakingDAGArgColons",
        &mut style.align_consecutive_table_gen_breaking_dag_arg_colons,
    );
    io.map(
        "AlignConsecutiveTableGenCondOperatorColons",
        &mut style.align_consecutive_table_gen_cond_operator_colons,
    );
    io.map(
        "AlignConsecutiveTableGenDefinitionColons",
        &mut style.align_consecutive_table_gen_definition_colons,
    );
    io.map("AlignEscapedNewlines", &mut style.align_escaped_newlines);
    io.map("AlignOperands", &mut style.align_operands);
    io.map("AlignTrailingComments", &mut style.align_trailing_comments);
    io.map(
        "AllowAllArgumentsOnNextLine",
        &mut style.allow_all_arguments_on_next_line,
    );
    io.map(
        "AllowAllParametersOfDeclarationOnNextLine",
        &mut style.allow_all_parameters_of_declaration_on_next_line,
    );
    io.map(
        "AllowBreakBeforeNoexceptSpecifier",
        &mut style.allow_break_before_noexcept_specifier,
    );
    io.map(
        "AllowBreakBeforeQtProperty",
        &mut style.allow_break_before_qt_property,
    );
    io.map(
        "AllowShortBlocksOnASingleLine",
        &mut style.allow_short_blocks_on_a_single_line,
    );
    io.map(
        "AllowShortCaseExpressionOnASingleLine",
        &mut style.allow_short_case_expression_on_a_single_line,
    );
    io.map(
        "AllowShortCaseLabelsOnASingleLine",
        &mut style.allow_short_case_labels_on_a_single_line,
    );
    io.map(
        "AllowShortCompoundRequirementOnASingleLine",
        &mut style.allow_short_compound_requirement_on_a_single_line,
    );
    io.map(
        "AllowShortEnumsOnASingleLine",
        &mut style.allow_short_enums_on_a_single_line,
    );
    io.map(
        "AllowShortFunctionsOnASingleLine",
        &mut style.allow_short_functions_on_a_single_line,
    );
    io.map(
        "AllowShortIfStatementsOnASingleLine",
        &mut style.allow_short_if_statements_on_a_single_line,
    );
    io.map(
        "AllowShortLambdasOnASingleLine",
        &mut style.allow_short_lambdas_on_a_single_line,
    );
    io.map(
        "AllowShortLoopsOnASingleLine",
        &mut style.allow_short_loops_on_a_single_line,
    );
    io.map(
        "AllowShortNamespacesOnASingleLine",
        &mut style.allow_short_namespaces_on_a_single_line,
    );
    io.map(
        "AllowShortRecordOnASingleLine",
        &mut style.allow_short_record_on_a_single_line,
    );
    io.map(
        "AlwaysBreakAfterDefinitionReturnType",
        &mut style.always_break_after_definition_return_type,
    );
    io.map(
        "AlwaysBreakBeforeMultilineStrings",
        &mut style.always_break_before_multiline_strings,
    );
    io.map("AttributeMacros", &mut style.attribute_macros);
    io.map(
        "BinPackLongBracedList",
        &mut style.bin_pack_long_braced_list,
    );
    io.map("BitFieldColonSpacing", &mut style.bit_field_colon_spacing);
    io.map(
        "BracedInitializerIndentWidth",
        &mut style.braced_initializer_indent_width,
    );
    io.map("BraceWrapping", &mut style.brace_wrapping);
    io.map(
        "BreakAdjacentStringLiterals",
        &mut style.break_adjacent_string_literals,
    );
    io.map("BreakAfterAttributes", &mut style.break_after_attributes);
    io.map(
        "BreakAfterJavaFieldAnnotations",
        &mut style.break_after_java_field_annotations,
    );
    io.map(
        "BreakAfterOpenBracketBracedList",
        &mut style.break_after_open_bracket_braced_list,
    );
    io.map(
        "BreakAfterOpenBracketFunction",
        &mut style.break_after_open_bracket_function,
    );
    io.map(
        "BreakAfterOpenBracketIf",
        &mut style.break_after_open_bracket_if,
    );
    io.map(
        "BreakAfterOpenBracketLoop",
        &mut style.break_after_open_bracket_loop,
    );
    io.map(
        "BreakAfterOpenBracketSwitch",
        &mut style.break_after_open_bracket_switch,
    );
    io.map("BreakAfterReturnType", &mut style.break_after_return_type);
    io.map("BreakArrays", &mut style.break_arrays);
    io.map(
        "BreakBeforeBinaryOperators",
        &mut style.break_before_binary_operators,
    );
    io.map(
        "BreakBeforeCloseBracketBracedList",
        &mut style.break_before_close_bracket_braced_list,
    );
    io.map(
        "BreakBeforeCloseBracketFunction",
        &mut style.break_before_close_bracket_function,
    );
    io.map(
        "BreakBeforeCloseBracketIf",
        &mut style.break_before_close_bracket_if,
    );
    io.map(
        "BreakBeforeCloseBracketLoop",
        &mut style.break_before_close_bracket_loop,
    );
    io.map(
        "BreakBeforeCloseBracketSwitch",
        &mut style.break_before_close_bracket_switch,
    );
    io.map(
        "BreakBeforeConceptDeclarations",
        &mut style.break_before_concept_declarations,
    );
    io.map("BreakBeforeBraces", &mut style.break_before_braces);
    io.map(
        "BreakBeforeInlineASMColon",
        &mut style.break_before_inline_asm_colon,
    );
    io.map("BreakBeforeReturnType", &mut style.break_before_return_type);
    io.map(
        "BreakBeforeTemplateCloser",
        &mut style.break_before_template_closer,
    );
    io.map(
        "BreakBeforeTernaryOperators",
        &mut style.break_before_ternary_operators,
    );
    io.map("BreakBinaryOperations", &mut style.break_binary_operations);
    io.map(
        "BreakConstructorInitializers",
        &mut style.break_constructor_initializers,
    );
    io.map(
        "BreakFunctionDeclarationParameters",
        &mut style.break_function_declaration_parameters,
    );
    io.map(
        "BreakFunctionDefinitionParameters",
        &mut style.break_function_definition_parameters,
    );
    io.map("BreakInheritanceList", &mut style.break_inheritance_list);
    io.map("BreakStringLiterals", &mut style.break_string_literals);
    io.map(
        "BreakTemplateDeclarations",
        &mut style.break_template_declarations,
    );
    io.map("ColumnLimit", &mut style.column_limit);
    io.map("CommentPragmas", &mut style.comment_pragmas);
    io.map("CompactNamespaces", &mut style.compact_namespaces);
    io.map(
        "ConstructorInitializerIndentWidth",
        &mut style.constructor_initializer_indent_width,
    );
    io.map(
        "ContinuationIndentWidth",
        &mut style.continuation_indent_width,
    );
    io.map("Cpp11BracedListStyle", &mut style.cpp11_braced_list_style);
    io.map(
        "DerivePointerAlignment",
        &mut style.derive_pointer_alignment,
    );
    io.map("DisableFormat", &mut style.disable_format);
    io.map(
        "EmptyLineAfterAccessModifier",
        &mut style.empty_line_after_access_modifier,
    );
    io.map(
        "EmptyLineBeforeAccessModifier",
        &mut style.empty_line_before_access_modifier,
    );
    io.map("EnumTrailingComma", &mut style.enum_trailing_comma);
    io.map(
        "ExperimentalAutoDetectBinPacking",
        &mut style.experimental_auto_detect_bin_packing,
    );
    io.map("FixNamespaceComments", &mut style.fix_namespace_comments);
    io.map("ForEachMacros", &mut style.for_each_macros);
    io.map("IfMacros", &mut style.if_macros);
    io.map("IncludeBlocks", &mut style.include_style.include_blocks);
    io.map(
        "IncludeCategories",
        &mut style.include_style.include_categories,
    );
    io.map(
        "IncludeIsMainRegex",
        &mut style.include_style.include_is_main_regex,
    );
    io.map(
        "IncludeIsMainSourceRegex",
        &mut style.include_style.include_is_main_source_regex,
    );
    io.map("IndentAccessModifiers", &mut style.indent_access_modifiers);
    io.map("IndentCaseBlocks", &mut style.indent_case_blocks);
    io.map("IndentCaseLabels", &mut style.indent_case_labels);
    io.map("IndentExportBlock", &mut style.indent_export_block);
    io.map("IndentExternBlock", &mut style.indent_extern_block);
    io.map("IndentGotoLabels", &mut style.indent_goto_labels);
    io.map("IndentPPDirectives", &mut style.indent_pp_directives);
    io.map("IndentRequiresClause", &mut style.indent_requires_clause);
    io.map("IndentWidth", &mut style.indent_width);
    io.map(
        "IndentWrappedFunctionNames",
        &mut style.indent_wrapped_function_names,
    );
    io.map("InsertBraces", &mut style.insert_braces);
    io.map("InsertNewlineAtEOF", &mut style.insert_newline_at_eof);
    io.map("InsertTrailingCommas", &mut style.insert_trailing_commas);
    io.map(
        "IntegerLiteralSeparator",
        &mut style.integer_literal_separator,
    );
    io.map("JavaImportGroups", &mut style.java_import_groups);
    io.map("JavaScriptQuotes", &mut style.java_script_quotes);
    io.map("JavaScriptWrapImports", &mut style.java_script_wrap_imports);
    io.map("KeepEmptyLines", &mut style.keep_empty_lines);
    io.map("KeepFormFeed", &mut style.keep_form_feed);
    io.map("LambdaBodyIndentation", &mut style.lambda_body_indentation);
    io.map("LineEnding", &mut style.line_ending);
    io.map("MacroBlockBegin", &mut style.macro_block_begin);
    io.map("MacroBlockEnd", &mut style.macro_block_end);
    io.map("Macros", &mut style.macros);
    io.map(
        "MacrosSkippedByRemoveParentheses",
        &mut style.macros_skipped_by_remove_parentheses,
    );
    io.map(
        "MainIncludeChar",
        &mut style.include_style.main_include_char,
    );
    io.map("MaxEmptyLinesToKeep", &mut style.max_empty_lines_to_keep);
    io.map("NamespaceIndentation", &mut style.namespace_indentation);
    io.map("NamespaceMacros", &mut style.namespace_macros);
    io.map("NumericLiteralCase", &mut style.numeric_literal_case);
    io.map(
        "ObjCBinPackProtocolList",
        &mut style.objc_bin_pack_protocol_list,
    );
    io.map("ObjCBlockIndentWidth", &mut style.objc_block_indent_width);
    io.map(
        "ObjCBreakBeforeNestedBlockParam",
        &mut style.objc_break_before_nested_block_param,
    );
    io.map(
        "ObjCPropertyAttributeOrder",
        &mut style.objc_property_attribute_order,
    );
    io.map(
        "ObjCSpaceAfterMethodDeclarationPrefix",
        &mut style.objc_space_after_method_declaration_prefix,
    );
    io.map(
        "ObjCSpaceAfterProperty",
        &mut style.objc_space_after_property,
    );
    io.map(
        "ObjCSpaceBeforeProtocolList",
        &mut style.objc_space_before_protocol_list,
    );
    io.map(
        "OneLineFormatOffRegex",
        &mut style.one_line_format_off_regex,
    );
    io.map("PackArguments", &mut style.pack_arguments);
    io.map(
        "PackConstructorInitializers",
        &mut style.pack_constructor_initializers,
    );
    io.map("PackParameters", &mut style.pack_parameters);
    io.map(
        "PenaltyBreakAssignment",
        &mut style.penalty_break_assignment,
    );
    io.map(
        "PenaltyBreakBeforeFirstCallParameter",
        &mut style.penalty_break_before_first_call_parameter,
    );
    io.map(
        "PenaltyBreakBeforeMemberAccess",
        &mut style.penalty_break_before_member_access,
    );
    io.map("PenaltyBreakComment", &mut style.penalty_break_comment);
    io.map(
        "PenaltyBreakFirstLessLess",
        &mut style.penalty_break_first_less_less,
    );
    io.map(
        "PenaltyBreakOpenParenthesis",
        &mut style.penalty_break_open_parenthesis,
    );
    io.map(
        "PenaltyBreakScopeResolution",
        &mut style.penalty_break_scope_resolution,
    );
    io.map("PenaltyBreakString", &mut style.penalty_break_string);
    io.map(
        "PenaltyBreakTemplateDeclaration",
        &mut style.penalty_break_template_declaration,
    );
    io.map(
        "PenaltyExcessCharacter",
        &mut style.penalty_excess_character,
    );
    io.map(
        "PenaltyIndentedWhitespace",
        &mut style.penalty_indented_whitespace,
    );
    io.map(
        "PenaltyReturnTypeOnItsOwnLine",
        &mut style.penalty_return_type_on_its_own_line,
    );
    io.map("PointerAlignment", &mut style.pointer_alignment);
    io.map("PPIndentWidth", &mut style.pp_indent_width);
    io.map("QualifierAlignment", &mut style.qualifier_alignment);
    match style.qualifier_alignment {
        QualifierAlignmentStyle::Leave => {}
        QualifierAlignmentStyle::Right => {
            style.qualifier_order = ["type", "const", "volatile"].map(str::to_owned).to_vec();
        }
        QualifierAlignmentStyle::Left => {
            style.qualifier_order = ["const", "volatile", "type"].map(str::to_owned).to_vec();
        }
        QualifierAlignmentStyle::Custom => io.map("QualifierOrder", &mut style.qualifier_order),
    }
    io.map("RawStringFormats", &mut style.raw_string_formats);
    io.map("ReferenceAlignment", &mut style.reference_alignment);
    io.map("ReflowComments", &mut style.reflow_comments);
    io.map("RemoveBracesLLVM", &mut style.remove_braces_llvm);
    io.map(
        "RemoveEmptyLinesInUnwrappedLines",
        &mut style.remove_empty_lines_in_unwrapped_lines,
    );
    io.map("RemoveParentheses", &mut style.remove_parentheses);
    io.map("RemoveSemicolon", &mut style.remove_semicolon);
    io.map(
        "RequiresClausePosition",
        &mut style.requires_clause_position,
    );
    io.map(
        "RequiresExpressionIndentation",
        &mut style.requires_expression_indentation,
    );
    io.map(
        "SeparateDefinitionBlocks",
        &mut style.separate_definition_blocks,
    );
    io.map("ShortNamespaceLines", &mut style.short_namespace_lines);
    io.map(
        "SkipMacroDefinitionBody",
        &mut style.skip_macro_definition_body,
    );
    io.map("SortIncludes", &mut style.sort_includes);
    io.map("SortJavaStaticImport", &mut style.sort_java_static_import);
    io.map("SortUsingDeclarations", &mut style.sort_using_declarations);
    io.map("SpaceAfterCStyleCast", &mut style.space_after_cstyle_cast);
    io.map("SpaceAfterLogicalNot", &mut style.space_after_logical_not);
    io.map(
        "SpaceAfterOperatorKeyword",
        &mut style.space_after_operator_keyword,
    );
    io.map(
        "SpaceAfterTemplateKeyword",
        &mut style.space_after_template_keyword,
    );
    io.map(
        "SpaceAroundPointerQualifiers",
        &mut style.space_around_pointer_qualifiers,
    );
    io.map(
        "SpaceBeforeAssignmentOperators",
        &mut style.space_before_assignment_operators,
    );
    io.map("SpaceBeforeCaseColon", &mut style.space_before_case_colon);
    io.map(
        "SpaceBeforeCpp11BracedList",
        &mut style.space_before_cpp11_braced_list,
    );
    io.map(
        "SpaceBeforeCtorInitializerColon",
        &mut style.space_before_ctor_initializer_colon,
    );
    io.map(
        "SpaceBeforeEnumUnderlyingTypeColon",
        &mut style.space_before_enum_underlying_type_colon,
    );
    io.map(
        "SpaceBeforeInheritanceColon",
        &mut style.space_before_inheritance_colon,
    );
    io.map("SpaceBeforeJsonColon", &mut style.space_before_json_colon);
    io.map("SpaceBeforeParens", &mut style.space_before_parens);
    io.map(
        "SpaceBeforeParensOptions",
        &mut style.space_before_parens_options,
    );
    io.map(
        "SpaceBeforeRangeBasedForLoopColon",
        &mut style.space_before_range_based_for_loop_colon,
    );
    io.map(
        "SpaceBeforeSquareBrackets",
        &mut style.space_before_square_brackets,
    );
    io.map("SpaceInEmptyBraces", &mut style.space_in_empty_braces);
    io.map(
        "SpacesBeforeTrailingComments",
        &mut style.spaces_before_trailing_comments,
    );
    io.map("SpacesInAngles", &mut style.spaces_in_angles);
    io.map(
        "SpacesInContainerLiterals",
        &mut style.spaces_in_container_literals,
    );
    io.map(
        "SpacesInLineCommentPrefix",
        &mut style.spaces_in_line_comment_prefix,
    );
    io.map("SpacesInParens", &mut style.spaces_in_parens);
    io.map("SpacesInParensOptions", &mut style.spaces_in_parens_options);
    io.map(
        "SpacesInSquareBrackets",
        &mut style.spaces_in_square_brackets,
    );
    io.map("Standard", &mut style.standard);
    io.map(
        "StatementAttributeLikeMacros",
        &mut style.statement_attribute_like_macros,
    );
    io.map("StatementMacros", &mut style.statement_macros);
    io.map(
        "TableGenBreakingDAGArgOperators",
        &mut style.table_gen_breaking_dag_arg_operators,
    );
    io.map(
        "TableGenBreakInsideDAGArg",
        &mut style.table_gen_break_inside_dag_arg,
    );
    io.map("TabWidth", &mut style.tab_width);
    io.map("TemplateNames", &mut style.template_names);
    io.map("TypeNames", &mut style.type_names);
    io.map("TypenameMacros", &mut style.typename_macros);
    io.map("UseTab", &mut style.use_tab);
    io.map("VariableTemplates", &mut style.variable_templates);
    io.map(
        "VerilogBreakBetweenInstancePorts",
        &mut style.verilog_break_between_instance_ports,
    );
    io.map(
        "WhitespaceSensitiveMacros",
        &mut style.whitespace_sensitive_macros,
    );
    io.map(
        "WrapNamespaceBodyWithEmptyLines",
        &mut style.wrap_namespace_body_with_empty_lines,
    );
}

fn apply_legacy_options(style: &mut FormatStyle, legacy: &LegacyOptions, based_on: &str) {
    if style.break_after_return_type == ReturnTypeBreakingStyle::None {
        match style.always_break_after_definition_return_type {
            DefinitionReturnTypeBreakingStyle::None => {}
            DefinitionReturnTypeBreakingStyle::All => {
                style.break_after_return_type = ReturnTypeBreakingStyle::AllDefinitions;
            }
            DefinitionReturnTypeBreakingStyle::TopLevel => {
                style.break_after_return_type = ReturnTypeBreakingStyle::TopLevelDefinitions;
            }
        }
    }

    if legacy.break_before_inheritance_comma
        && style.break_inheritance_list == BreakInheritanceListStyle::BeforeColon
    {
        style.break_inheritance_list = BreakInheritanceListStyle::BeforeComma;
    }

    if legacy.break_constructor_initializers_before_comma
        && style.break_constructor_initializers == BreakConstructorInitializersStyle::BeforeColon
    {
        style.break_constructor_initializers = BreakConstructorInitializersStyle::BeforeComma;
    }

    if !is_google_or_chromium(based_on) {
        if style.pack_constructor_initializers == PackConstructorInitializersStyle::BinPack
            && legacy.on_current_line
        {
            style.pack_constructor_initializers = if legacy.on_next_line {
                PackConstructorInitializersStyle::NextLine
            } else {
                PackConstructorInitializersStyle::CurrentLine
            };
        }
    } else if style.pack_constructor_initializers == PackConstructorInitializersStyle::NextLine {
        if !legacy.on_current_line {
            style.pack_constructor_initializers = PackConstructorInitializersStyle::BinPack;
        } else if !legacy.on_next_line {
            style.pack_constructor_initializers = PackConstructorInitializersStyle::CurrentLine;
        }
    }

    if style.line_ending == LineEndingStyle::DeriveLF {
        if !legacy.derive_line_ending {
            style.line_ending = if legacy.use_crlf {
                LineEndingStyle::CRLF
            } else {
                LineEndingStyle::LF
            };
        } else if legacy.use_crlf {
            style.line_ending = LineEndingStyle::DeriveCRLF;
        }
    }

    if legacy.space_in_empty_block && style.space_in_empty_braces == SpaceInEmptyBracesStyle::Never
    {
        style.space_in_empty_braces = SpaceInEmptyBracesStyle::Block;
    }

    if style.spaces_in_parens != SpacesInParensStyle::Custom
        && (legacy.spaces_in_parentheses
            || legacy.space_in_empty_parentheses
            || legacy.spaces_in_conditional_statement
            || legacy.spaces_in_cstyle_cast_parentheses)
    {
        style.spaces_in_parens_options = SpacesInParensCustom {
            except_double_parentheses: false,
            in_conditional_statements: legacy.spaces_in_parentheses
                || legacy.spaces_in_conditional_statement,
            in_cstyle_casts: legacy.spaces_in_cstyle_cast_parentheses,
            in_empty_parentheses: legacy.space_in_empty_parentheses,
            other: legacy.spaces_in_parentheses,
        };
        style.spaces_in_parens = SpacesInParensStyle::Custom;
    }
}

fn map_style(style: &mut FormatStyle, io: &mut dyn Io) {
    io.map("Language", &mut style.language);
    if io.outputting() {
        io.map("AlignAfterOpenBracket", &mut style.align_after_open_bracket);
        map_options(style, io);
        return;
    }

    let mut based_on = String::new();
    io.map("BasedOnStyle", &mut based_on);
    if !based_on.is_empty() {
        let language = style.language;
        if !apply_predefined_style(&based_on, io.context_language(), style) {
            io.set_error(&format!("Unknown value for BasedOnStyle: {based_on}"));
            return;
        }
        style.language = language;
    }
    let mut legacy = LegacyOptions::new(is_google_or_chromium(&based_on));
    read_bracket_alignment(style, io, &based_on);
    read_legacy_options(style, io, &mut legacy);
    map_options(style, io);
    apply_legacy_options(style, &legacy, &based_on);
}

impl Yaml for FormatStyle {
    fn yamlize(&mut self, io: &mut dyn Io) {
        io.begin_mapping();
        map_style(self, io);
        io.end_mapping();
    }
}
