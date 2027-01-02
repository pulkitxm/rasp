use std::collections::BTreeMap;

pub use super::config_file::config_path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Indent {
    Tabs(usize),
    Spaces(usize),
}

pub const MAXIMUM_SPACES: usize = 255;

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
pub enum MultilineTrailingCommaBehavior {
    AlwaysUsed,
    NeverUsed,
    KeptAsWritten,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrderedImportsConfiguration {
    pub include_conditional_imports: bool,
    pub should_group_imports: bool,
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
    pub multiline_trailing_comma_behavior: MultilineTrailingCommaBehavior,
    pub multi_element_collection_trailing_commas: bool,
    pub reflow_multiline_string_literals: MultilineStringReflowBehavior,
    pub indent_blank_lines: bool,
    pub ordered_imports: OrderedImportsConfiguration,
}

const DEFAULT_RULE_ENABLEMENTS: [(&str, bool); 43] = [
    ("AllPublicDeclarationsHaveDocumentation", false),
    ("AlwaysUseLiteralForEmptyCollectionInit", false),
    ("AlwaysUseLowerCamelCase", true),
    ("AmbiguousTrailingClosureOverload", true),
    ("AvoidRetroactiveConformances", true),
    ("BeginDocumentationCommentWithOneLineSummary", false),
    ("DoNotUseSemicolons", true),
    ("DontRepeatTypeInStaticProperties", true),
    ("FileScopedDeclarationPrivacy", true),
    ("FullyIndirectEnum", true),
    ("GroupNumericLiterals", true),
    ("IdentifiersMustBeASCII", true),
    ("NeverForceUnwrap", false),
    ("NeverUseForceTry", false),
    ("NeverUseImplicitlyUnwrappedOptionals", false),
    ("NoAccessLevelOnExtensionDeclaration", true),
    ("NoAssignmentInExpressions", true),
    ("NoBlockComments", true),
    ("NoCasesWithOnlyFallthrough", true),
    ("NoEmptyLinesOpeningClosingBraces", false),
    ("NoEmptyTrailingClosureParentheses", true),
    ("NoLabelsInCasePatterns", true),
    ("NoLeadingUnderscores", false),
    ("NoParensAroundConditions", true),
    ("NoPlaygroundLiterals", true),
    ("NoVoidReturnOnFunctionSignature", true),
    ("OmitExplicitReturns", false),
    ("OneCasePerLine", true),
    ("OneVariableDeclarationPerLine", true),
    ("OnlyOneTrailingClosureArgument", true),
    ("OrderedImports", true),
    ("ReplaceForEachWithForLoop", true),
    ("ReturnVoidInsteadOfEmptyTuple", true),
    ("TypeNamesShouldBeCapitalized", true),
    ("UseEarlyExits", false),
    ("UseExplicitNilCheckInConditions", true),
    ("UseLetInEveryBoundCaseVariable", true),
    ("UseShorthandTypeNames", true),
    ("UseSingleLinePropertyGetter", true),
    ("UseSynthesizedInitializer", true),
    ("UseTripleSlashForDocumentationComments", true),
    ("UseWhereClausesInForLoops", false),
    ("ValidateDocumentationComments", false),
];

pub fn rule_names() -> impl Iterator<Item = &'static str> {
    DEFAULT_RULE_ENABLEMENTS.iter().map(|(name, _)| *name)
}

pub fn is_rule(name: &str) -> bool {
    rule_names().any(|known| known == name)
}

impl Default for Configuration {
    fn default() -> Self {
        Self {
            rules: DEFAULT_RULE_ENABLEMENTS
                .iter()
                .map(|(name, enabled)| ((*name).to_owned(), *enabled))
                .collect(),
            maximum_blank_lines: 1,
            line_length: 100,
            tab_width: 8,
            indentation: Indent::Spaces(2),
            spaces_before_end_of_line_comments: 2,
            respects_existing_line_breaks: true,
            line_break_before_control_flow_keywords: false,
            line_break_before_each_argument: false,
            line_break_before_each_generic_requirement: false,
            line_break_between_declaration_attributes: false,
            prioritize_keeping_function_output_together: false,
            indent_conditional_compilation_blocks: true,
            line_break_around_multiline_expression_chain_components: false,
            file_scoped_declaration_privacy: FileScopedAccessLevel::Private,
            indent_switch_case_labels: false,
            spaces_around_range_formation_operators: false,
            no_assignment_in_expressions_allowed_functions: vec!["XCTAssertNoThrow".to_owned()],
            multiline_trailing_comma_behavior: MultilineTrailingCommaBehavior::KeptAsWritten,
            multi_element_collection_trailing_commas: true,
            reflow_multiline_string_literals: MultilineStringReflowBehavior::Never,
            indent_blank_lines: false,
            ordered_imports: OrderedImportsConfiguration {
                include_conditional_imports: false,
                should_group_imports: true,
            },
        }
    }
}
