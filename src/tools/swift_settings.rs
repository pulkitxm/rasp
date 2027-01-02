use std::collections::BTreeMap;

use rasp_swift::format::config::{
    Configuration, FileScopedAccessLevel, Indent, MAXIMUM_SPACES, MultilineStringReflowBehavior,
    MultilineTrailingCommaBehavior, OrderedImportsConfiguration, is_rule, rule_names,
};
use rasp_swift::format::lint::is_reporting;
use schemars::JsonSchema;
use serde::Deserialize;

fn code_rules() -> impl Iterator<Item = &'static str> {
    rule_names().filter(|rule| !is_reporting(rule))
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum SwiftTrailingComma {
    AlwaysUsed,
    NeverUsed,
    KeptAsWritten,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum SwiftReflow {
    Never,
    OnlyLinesOverLength,
    Always,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum SwiftAccessLevel {
    Private,
    Fileprivate,
}

#[derive(Debug, Clone, Copy, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SwiftPrivacy {
    access_level: SwiftAccessLevel,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SwiftAssignments {
    allowed_functions: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
struct SwiftImports {
    include_conditional_imports: Option<bool>,
    should_group_imports: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct SwiftFormat {
    print_width: Option<usize>,
    #[schemars(range(max = 255))]
    tab_width: Option<usize>,
    use_tabs: Option<bool>,
    maximum_blank_lines: Option<usize>,
    #[schemars(range(max = 255))]
    spaces_before_end_of_line_comments: Option<usize>,
    respects_existing_line_breaks: Option<bool>,
    line_break_before_control_flow_keywords: Option<bool>,
    line_break_before_each_argument: Option<bool>,
    line_break_before_each_generic_requirement: Option<bool>,
    line_break_between_declaration_attributes: Option<bool>,
    line_break_around_multiline_expression_chain_components: Option<bool>,
    prioritize_keeping_function_output_together: Option<bool>,
    indent_conditional_compilation_blocks: Option<bool>,
    indent_switch_case_labels: Option<bool>,
    indent_blank_lines: Option<bool>,
    spaces_around_range_formation_operators: Option<bool>,
    multi_element_collection_trailing_commas: Option<bool>,
    multiline_trailing_comma_behavior: Option<SwiftTrailingComma>,
    reflow_multiline_string_literals: Option<SwiftReflow>,
    file_scoped_declaration_privacy: Option<SwiftPrivacy>,
    no_assignment_in_expressions: Option<SwiftAssignments>,
    ordered_imports: SwiftImports,
    rules: BTreeMap<String, bool>,
}

impl SwiftFormat {
    pub(crate) fn check(&self) -> anyhow::Result<()> {
        for (name, value) in [
            ("tab_width", self.tab_width),
            (
                "spaces_before_end_of_line_comments",
                self.spaces_before_end_of_line_comments,
            ),
        ] {
            if let Some(value) = value.filter(|value| *value > MAXIMUM_SPACES) {
                anyhow::bail!(
                    "`{name}` in [fmt.swift] is {value}, and the largest value is {MAXIMUM_SPACES}"
                );
            }
        }
        for rule in self.rules.keys() {
            if is_reporting(rule) {
                anyhow::bail!(
                    "rule `{rule}` in [fmt.swift] only reports; set `\"swift-format/{rule}\"` under [rules] instead"
                );
            }
            if !is_rule(rule) {
                let names: Vec<&str> = code_rules().collect();
                anyhow::bail!(
                    "unknown rule `{rule}` in [fmt.swift]{}",
                    crate::rules::closest(rule, &names)
                );
            }
        }
        Ok(())
    }

    pub(crate) fn configuration(&self) -> Configuration {
        let defaults = Configuration::default();
        let own_width = self.tab_width;
        let mut rules = defaults.rules;
        rules.extend(
            self.rules
                .iter()
                .map(|(rule, is_on)| (rule.clone(), *is_on)),
        );
        Configuration {
            rules,
            line_length: self.print_width.unwrap_or(defaults.line_length),
            tab_width: own_width.unwrap_or(defaults.tab_width),
            indentation: match (self.use_tabs, own_width) {
                (Some(true), _) => Indent::Tabs(1),
                (_, Some(width)) => Indent::Spaces(width),
                _ => defaults.indentation,
            },
            maximum_blank_lines: self
                .maximum_blank_lines
                .unwrap_or(defaults.maximum_blank_lines),
            spaces_before_end_of_line_comments: self
                .spaces_before_end_of_line_comments
                .unwrap_or(defaults.spaces_before_end_of_line_comments),
            respects_existing_line_breaks: self
                .respects_existing_line_breaks
                .unwrap_or(defaults.respects_existing_line_breaks),
            line_break_before_control_flow_keywords: self
                .line_break_before_control_flow_keywords
                .unwrap_or(defaults.line_break_before_control_flow_keywords),
            line_break_before_each_argument: self
                .line_break_before_each_argument
                .unwrap_or(defaults.line_break_before_each_argument),
            line_break_before_each_generic_requirement: self
                .line_break_before_each_generic_requirement
                .unwrap_or(defaults.line_break_before_each_generic_requirement),
            line_break_between_declaration_attributes: self
                .line_break_between_declaration_attributes
                .unwrap_or(defaults.line_break_between_declaration_attributes),
            line_break_around_multiline_expression_chain_components: self
                .line_break_around_multiline_expression_chain_components
                .unwrap_or(defaults.line_break_around_multiline_expression_chain_components),
            prioritize_keeping_function_output_together: self
                .prioritize_keeping_function_output_together
                .unwrap_or(defaults.prioritize_keeping_function_output_together),
            indent_conditional_compilation_blocks: self
                .indent_conditional_compilation_blocks
                .unwrap_or(defaults.indent_conditional_compilation_blocks),
            indent_switch_case_labels: self
                .indent_switch_case_labels
                .unwrap_or(defaults.indent_switch_case_labels),
            indent_blank_lines: self
                .indent_blank_lines
                .unwrap_or(defaults.indent_blank_lines),
            spaces_around_range_formation_operators: self
                .spaces_around_range_formation_operators
                .unwrap_or(defaults.spaces_around_range_formation_operators),
            multi_element_collection_trailing_commas: self
                .multi_element_collection_trailing_commas
                .unwrap_or(defaults.multi_element_collection_trailing_commas),
            multiline_trailing_comma_behavior: self.multiline_trailing_comma_behavior.map_or(
                defaults.multiline_trailing_comma_behavior,
                |behavior| match behavior {
                    SwiftTrailingComma::AlwaysUsed => MultilineTrailingCommaBehavior::AlwaysUsed,
                    SwiftTrailingComma::NeverUsed => MultilineTrailingCommaBehavior::NeverUsed,
                    SwiftTrailingComma::KeptAsWritten => {
                        MultilineTrailingCommaBehavior::KeptAsWritten
                    }
                },
            ),
            reflow_multiline_string_literals: self.reflow_multiline_string_literals.map_or(
                defaults.reflow_multiline_string_literals,
                |behavior| match behavior {
                    SwiftReflow::Never => MultilineStringReflowBehavior::Never,
                    SwiftReflow::OnlyLinesOverLength => {
                        MultilineStringReflowBehavior::OnlyLinesOverLength
                    }
                    SwiftReflow::Always => MultilineStringReflowBehavior::Always,
                },
            ),
            file_scoped_declaration_privacy: self.file_scoped_declaration_privacy.map_or(
                defaults.file_scoped_declaration_privacy,
                |privacy| match privacy.access_level {
                    SwiftAccessLevel::Private => FileScopedAccessLevel::Private,
                    SwiftAccessLevel::Fileprivate => FileScopedAccessLevel::Fileprivate,
                },
            ),
            no_assignment_in_expressions_allowed_functions: self
                .no_assignment_in_expressions
                .as_ref()
                .map_or(
                    defaults.no_assignment_in_expressions_allowed_functions,
                    |own| own.allowed_functions.clone(),
                ),
            ordered_imports: OrderedImportsConfiguration {
                include_conditional_imports: self
                    .ordered_imports
                    .include_conditional_imports
                    .unwrap_or(defaults.ordered_imports.include_conditional_imports),
                should_group_imports: self
                    .ordered_imports
                    .should_group_imports
                    .unwrap_or(defaults.ordered_imports.should_group_imports),
            },
        }
    }
}
