use std::path::{Component, Path, PathBuf};

use super::config::{
    Configuration, FileScopedAccessLevel, Indent, MAXIMUM_SPACES, MultilineStringReflowBehavior,
    MultilineTrailingCommaBehavior, OrderedImportsConfiguration,
};
use super::json5::{JsonObject, JsonResult, JsonValue, parse_json5};

pub const SWIFT_FORMAT_FILENAME: &str = ".swift-format";

const HIGHEST_SUPPORTED_CONFIGURATION_VERSION: i64 = 1;

pub fn config_path(for_file: &Path) -> Option<PathBuf> {
    let path = standardized(for_file)?;
    let directory = if path.is_dir() {
        path.as_path()
    } else {
        path.parent()?
    };
    directory
        .ancestors()
        .map(|directory| directory.join(SWIFT_FORMAT_FILENAME))
        .find(|candidate| rasp_write::may_exist(candidate))
}

pub fn standardized(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in std::path::absolute(path).ok()?.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => _ = out.pop(),
            other => out.push(other),
        }
    }
    Some(out)
}

impl Configuration {
    pub fn from_json(text: &str) -> Result<Self, String> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        decode_configuration(&parse_json5(text)?.as_object()?)
    }
}

struct Decoder<'o, 'a> {
    object: &'o JsonObject<'a>,
}

impl<'o, 'a> Decoder<'o, 'a> {
    fn decode<T>(
        &self,
        key: &str,
        default: T,
        read: impl FnOnce(&'o JsonValue<'a>) -> JsonResult<T>,
    ) -> JsonResult<T> {
        match self.object.get(key) {
            None | Some(JsonValue::Null) => Ok(default),
            Some(value) => read(value).map_err(|error| at_key(key, &error)),
        }
    }

    fn required<T>(
        &self,
        key: &str,
        read: impl FnOnce(&'o JsonValue<'a>) -> JsonResult<T>,
    ) -> JsonResult<T> {
        let value = self
            .object
            .get(key)
            .ok_or_else(|| format!("the key \"{key}\" is missing"))?;
        read(value).map_err(|error| at_key(key, &error))
    }

    fn count(&self, key: &str, default: usize) -> JsonResult<usize> {
        self.decode(key, default, decode_count)
    }

    fn spaces(&self, key: &str, default: usize) -> JsonResult<usize> {
        self.decode(key, default, decode_spaces)
    }

    fn flag(&self, key: &str, default: bool) -> JsonResult<bool> {
        self.decode(key, default, JsonValue::as_bool)
    }
}

fn at_key(key: &str, error: &str) -> String {
    format!("at \"{key}\": {error}")
}

fn decode_configuration(object: &JsonObject<'_>) -> JsonResult<Configuration> {
    let decoder = Decoder { object };
    let version = decoder.decode("version", 1, JsonValue::as_integer)?;
    if version > HIGHEST_SUPPORTED_CONFIGURATION_VERSION {
        return Err(format!(
            "version {version} is not supported, the highest supported version is {HIGHEST_SUPPORTED_CONFIGURATION_VERSION}"
        ));
    }
    let defaults = Configuration::default();
    Ok(Configuration {
        maximum_blank_lines: decoder.count("maximumBlankLines", defaults.maximum_blank_lines)?,
        line_length: decoder.count("lineLength", defaults.line_length)?,
        spaces_before_end_of_line_comments: decoder.spaces(
            "spacesBeforeEndOfLineComments",
            defaults.spaces_before_end_of_line_comments,
        )?,
        tab_width: decoder.spaces("tabWidth", defaults.tab_width)?,
        indentation: decoder.decode("indentation", defaults.indentation, decode_indent)?,
        respects_existing_line_breaks: decoder.flag(
            "respectsExistingLineBreaks",
            defaults.respects_existing_line_breaks,
        )?,
        line_break_before_control_flow_keywords: decoder.flag(
            "lineBreakBeforeControlFlowKeywords",
            defaults.line_break_before_control_flow_keywords,
        )?,
        line_break_before_each_argument: decoder.flag(
            "lineBreakBeforeEachArgument",
            defaults.line_break_before_each_argument,
        )?,
        line_break_before_each_generic_requirement: decoder.flag(
            "lineBreakBeforeEachGenericRequirement",
            defaults.line_break_before_each_generic_requirement,
        )?,
        line_break_between_declaration_attributes: decoder.flag(
            "lineBreakBetweenDeclarationAttributes",
            defaults.line_break_between_declaration_attributes,
        )?,
        prioritize_keeping_function_output_together: decoder.flag(
            "prioritizeKeepingFunctionOutputTogether",
            defaults.prioritize_keeping_function_output_together,
        )?,
        indent_conditional_compilation_blocks: decoder.flag(
            "indentConditionalCompilationBlocks",
            defaults.indent_conditional_compilation_blocks,
        )?,
        line_break_around_multiline_expression_chain_components: decoder.flag(
            "lineBreakAroundMultilineExpressionChainComponents",
            defaults.line_break_around_multiline_expression_chain_components,
        )?,
        spaces_around_range_formation_operators: decoder.flag(
            "spacesAroundRangeFormationOperators",
            defaults.spaces_around_range_formation_operators,
        )?,
        file_scoped_declaration_privacy: decoder.decode(
            "fileScopedDeclarationPrivacy",
            defaults.file_scoped_declaration_privacy,
            decode_file_scoped_declaration_privacy,
        )?,
        indent_switch_case_labels: decoder
            .flag("indentSwitchCaseLabels", defaults.indent_switch_case_labels)?,
        no_assignment_in_expressions_allowed_functions: decoder.decode(
            "noAssignmentInExpressions",
            defaults.no_assignment_in_expressions_allowed_functions,
            decode_no_assignment_in_expressions,
        )?,
        multiline_trailing_comma_behavior: decoder.decode(
            "multilineTrailingCommaBehavior",
            defaults.multiline_trailing_comma_behavior,
            decode_multiline_trailing_comma_behavior,
        )?,
        multi_element_collection_trailing_commas: decoder.flag(
            "multiElementCollectionTrailingCommas",
            defaults.multi_element_collection_trailing_commas,
        )?,
        reflow_multiline_string_literals: decoder.decode(
            "reflowMultilineStringLiterals",
            defaults.reflow_multiline_string_literals,
            decode_multiline_string_reflow_behavior,
        )?,
        indent_blank_lines: decoder.flag("indentBlankLines", defaults.indent_blank_lines)?,
        ordered_imports: decoder.decode(
            "orderedImports",
            defaults.ordered_imports,
            decode_ordered_imports,
        )?,
        rules: decoder.decode("rules", defaults.rules, |value| {
            let rules = value.as_object()?;
            rules
                .into_iter()
                .map(|(name, enabled)| {
                    let enabled = enabled.as_bool().map_err(|error| at_key(&name, &error))?;
                    Ok((name, enabled))
                })
                .collect()
        })?,
    })
}

fn decode_count(value: &JsonValue<'_>) -> JsonResult<usize> {
    let count = value.as_integer()?;
    usize::try_from(count).map_err(|_| format!("the negative number {count} cannot be used"))
}

fn decode_spaces(value: &JsonValue<'_>) -> JsonResult<usize> {
    let count = decode_count(value)?;
    if count > MAXIMUM_SPACES {
        return Err(format!(
            "{count} is too large, the largest value is {MAXIMUM_SPACES}"
        ));
    }
    Ok(count)
}

fn decode_optional_spaces(value: &JsonValue<'_>) -> JsonResult<Option<usize>> {
    decode_spaces(value).map(Some)
}

fn decode_indent(value: &JsonValue<'_>) -> JsonResult<Indent> {
    let object = value.as_object()?;
    let decoder = Decoder { object: &object };
    let spaces = decoder.decode("spaces", None, decode_optional_spaces)?;
    let tabs = decoder.decode("tabs", None, decode_optional_spaces)?;
    match (spaces, tabs) {
        (Some(_), Some(_)) => Err("only one of \"tabs\" or \"spaces\" may be specified".to_owned()),
        (Some(count), None) => Ok(Indent::Spaces(count)),
        (None, Some(count)) => Ok(Indent::Tabs(count)),
        (None, None) => Err("one of \"tabs\" or \"spaces\" must be specified".to_owned()),
    }
}

fn decode_file_scoped_declaration_privacy(
    value: &JsonValue<'_>,
) -> JsonResult<FileScopedAccessLevel> {
    let object = value.as_object()?;
    Decoder { object: &object }.required("accessLevel", |level| match level.as_string()?.as_str() {
        "private" => Ok(FileScopedAccessLevel::Private),
        "fileprivate" => Ok(FileScopedAccessLevel::Fileprivate),
        other => unknown_value(other),
    })
}

fn decode_no_assignment_in_expressions(value: &JsonValue<'_>) -> JsonResult<Vec<String>> {
    let object = value.as_object()?;
    Decoder { object: &object }.required("allowedFunctions", |functions| {
        functions
            .as_array()?
            .iter()
            .map(JsonValue::as_string)
            .collect()
    })
}

fn decode_multiline_trailing_comma_behavior(
    value: &JsonValue<'_>,
) -> JsonResult<MultilineTrailingCommaBehavior> {
    match value.as_string()?.as_str() {
        "alwaysUsed" => Ok(MultilineTrailingCommaBehavior::AlwaysUsed),
        "neverUsed" => Ok(MultilineTrailingCommaBehavior::NeverUsed),
        "keptAsWritten" => Ok(MultilineTrailingCommaBehavior::KeptAsWritten),
        other => unknown_value(other),
    }
}

fn decode_ordered_imports(value: &JsonValue<'_>) -> JsonResult<OrderedImportsConfiguration> {
    let object = value.as_object()?;
    let decoder = Decoder { object: &object };
    Ok(OrderedImportsConfiguration {
        include_conditional_imports: decoder
            .required("includeConditionalImports", JsonValue::as_bool)?,
        should_group_imports: decoder.required("shouldGroupImports", JsonValue::as_bool)?,
    })
}

fn decode_multiline_string_reflow_behavior(
    value: &JsonValue<'_>,
) -> JsonResult<MultilineStringReflowBehavior> {
    if let JsonValue::String(_) = value {
        let name = value.as_string()?;
        return multiline_string_reflow_behavior(&name).map_or_else(|| unknown_value(&name), Ok);
    }
    let object = value.as_object()?;
    let mut behaviors = object
        .iter()
        .filter_map(|(name, value)| Some((multiline_string_reflow_behavior(name)?, value)));
    match (behaviors.next(), behaviors.next()) {
        (Some((behavior, value)), None) => value.as_object().map(|_| behavior),
        _ => Err("expected exactly one of never, onlyLinesOverLength and always".to_owned()),
    }
}

fn multiline_string_reflow_behavior(name: &str) -> Option<MultilineStringReflowBehavior> {
    match name {
        "never" => Some(MultilineStringReflowBehavior::Never),
        "onlyLinesOverLength" => Some(MultilineStringReflowBehavior::OnlyLinesOverLength),
        "always" => Some(MultilineStringReflowBehavior::Always),
        _ => None,
    }
}

fn unknown_value<T>(value: &str) -> JsonResult<T> {
    Err(format!("\"{value}\" is not a known value"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rejects(text: &str) -> bool {
        Configuration::from_json(text).is_err()
    }

    #[test]
    fn an_empty_object_or_null_values_give_the_defaults() {
        let nulls = r#"{"version": null, "lineLength": null, "rules": null, "indentation": null,
            "reflowMultilineStringLiterals": null, "somethingElse": {"a": [1, 2]}}"#;
        for text in ["{}", "\u{feff}{ }", nulls] {
            assert_eq!(
                Configuration::from_json(text),
                Ok(Configuration::default()),
                "{text}"
            );
        }
    }

    #[test]
    fn values_replace_the_defaults() {
        let text = r#"{
            // line comment
            "version": 1.0, "lineLength": 120.0, "indentation": {"tabs": 1, "spaces": null},
            fileScopedDeclarationPrivacy: {accessLevel: 'fileprivate'},
            "noAssignmentInExpressions": {"allowedFunctions": []},
            "multilineTrailingCommaBehavior": "neverUsed",
            "orderedImports": {"includeConditionalImports": true, "shouldGroupImports": false},
            "rules": {"OrderedImports": false},
        }"#;
        let configuration = Configuration::from_json(text).unwrap();
        assert_eq!(configuration.line_length, 120);
        assert_eq!(configuration.indentation, Indent::Tabs(1));
        assert_eq!(
            configuration.file_scoped_declaration_privacy,
            FileScopedAccessLevel::Fileprivate
        );
        assert_eq!(
            configuration.no_assignment_in_expressions_allowed_functions,
            Vec::<String>::new()
        );
        assert_eq!(
            configuration.multiline_trailing_comma_behavior,
            MultilineTrailingCommaBehavior::NeverUsed
        );
        assert!(configuration.ordered_imports.include_conditional_imports);
        assert!(!configuration.ordered_imports.should_group_imports);
        assert_eq!(configuration.rules.len(), 1);
    }

    #[test]
    fn reflow_behavior_is_a_name_or_an_object() {
        let behavior = |value: &str| {
            Configuration::from_json(&format!("{{reflowMultilineStringLiterals: {value}}}"))
                .map(|configuration| configuration.reflow_multiline_string_literals)
                .ok()
        };
        let always = Some(MultilineStringReflowBehavior::Always);
        for text in ["'always'", "{always: {}}", "{always: {a: 1}, other: 2}"] {
            assert_eq!(behavior(text), always, "{text}");
        }
        for text in [
            "'Always'",
            "{}",
            "{always: null}",
            "{always: {}, never: {}}",
            "true",
        ] {
            assert_eq!(behavior(text), None, "{text}");
        }
    }

    #[test]
    fn wrong_values_are_errors() {
        for text in [
            "[]",
            "null",
            "{version: 2}",
            "{lineLength: '100'}",
            "{lineLength: 1.5}",
            "{lineLength: true}",
            "{lineLength: -1}",
            "{indentBlankLines: 1}",
            "{indentation: {}}",
            "{indentation: {tabs: 1, spaces: 2}}",
            "{rules: {A: null}}",
            "{rules: []}",
            "{fileScopedDeclarationPrivacy: {}}",
            "{orderedImports: {shouldGroupImports: true}}",
            "{noAssignmentInExpressions: {allowedFunctions: [1]}}",
        ] {
            assert!(rejects(text), "{text}");
        }
    }

    #[test]
    fn no_line_gets_a_million_spaces() {
        for (key, at) in [
            ("{tabWidth: N}", "at \"tabWidth\": "),
            (
                "{spacesBeforeEndOfLineComments: N}",
                "at \"spacesBeforeEndOfLineComments\": ",
            ),
            (
                "{indentation: {spaces: N}}",
                "at \"indentation\": at \"spaces\": ",
            ),
            (
                "{indentation: {tabs: N}}",
                "at \"indentation\": at \"tabs\": ",
            ),
        ] {
            assert!(!rejects(&key.replace('N', "255")), "{key}");
            let error = Configuration::from_json(&key.replace('N', "1000000")).unwrap_err();
            let expected = format!("{at}1000000 is too large, the largest value is 255");
            assert_eq!(error, expected);
        }
        assert!(!rejects(
            "{lineLength: 1000000, maximumBlankLines: 1000000}"
        ));
    }

    #[test]
    fn the_closest_configuration_file_applies() {
        let root = std::env::temp_dir().join(format!("rasp-swift-config-{}", std::process::id()));
        let nested = root.join("a/b");
        std::fs::create_dir_all(&nested).unwrap();
        let outer = root.join(SWIFT_FORMAT_FILENAME);
        std::fs::write(&outer, "{}").unwrap();
        assert_eq!(config_path(&nested.join("x.swift")), Some(outer.clone()));
        assert_eq!(config_path(&nested.join("../../c/x.swift")), Some(outer));
        let inner = nested.join(SWIFT_FORMAT_FILENAME);
        std::fs::write(&inner, "{}").unwrap();
        assert_eq!(config_path(&nested), Some(inner.clone()));
        assert_eq!(config_path(&nested.join("x.swift")), Some(inner));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
