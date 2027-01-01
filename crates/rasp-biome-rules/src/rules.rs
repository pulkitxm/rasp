use biome_analyze::{Rule, RuleKey, RuleMeta, options::RuleOptions};
use biome_deserialize::{Deserializable, json::deserialize_from_json_str};
use biome_diagnostics::PrintDescription;
use biome_json_parser::JsonParserOptions;
use serde_json::Value;

pub(crate) fn read<Options: Default + Deserializable>(value: &Value) -> Result<Options, String> {
    if value.as_object().is_some_and(serde_json::Map::is_empty) {
        return Ok(Options::default());
    }
    let read = deserialize_from_json_str(&value.to_string(), JsonParserOptions::default(), "");
    let has_errors = read.has_errors();
    let (options, diagnostics) = read.consume();
    options.filter(|_| !has_errors).ok_or_else(|| {
        let messages: Vec<String> = diagnostics
            .iter()
            .map(|diagnostic| PrintDescription(diagnostic).to_string())
            .collect();
        messages.join(" ")
    })
}

macro_rules! rules {
    ($($group:ident::$file:ident::$rule:ident,)*) => {
        pub(crate) fn key(name: &str) -> Option<RuleKey> {
            $(if name == <crate::lint::$group::$file::$rule as RuleMeta>::METADATA.name {
                return Some(RuleKey::rule::<crate::lint::$group::$file::$rule>());
            })*
            None
        }

        pub(crate) fn options(name: &str, options: &Value) -> Result<RuleOptions, String> {
            $(if name == <crate::lint::$group::$file::$rule as RuleMeta>::METADATA.name {
                return read::<<crate::lint::$group::$file::$rule as Rule>::Options>(options)
                    .map(|options| RuleOptions::new(options, None));
            })*
            Ok(RuleOptions::new((), None))
        }
    };
}

rules! {
    a11y::no_svg_without_title::NoSvgWithoutTitle,
    complexity::no_flat_map_identity::NoFlatMapIdentity,
    complexity::no_redundant_default_export::NoRedundantDefaultExport,
    complexity::no_this_in_static::NoThisInStatic,
    complexity::no_unnecessary_template_expression::NoUnnecessaryTemplateExpression,
    complexity::no_useless_continue::NoUselessContinue,
    complexity::no_useless_string_raw::NoUselessStringRaw,
    complexity::use_arrow_function::UseArrowFunction,
    complexity::use_optional_chain::UseOptionalChain,
    complexity::use_simple_number_keys::UseSimpleNumberKeys,
    complexity::use_while::UseWhile,
    correctness::no_component_hook_factories::NoComponentHookFactories,
    correctness::no_global_dirname_filename::NoGlobalDirnameFilename,
    correctness::no_process_global::NoProcessGlobal,
    correctness::no_string_case_mismatch::NoStringCaseMismatch,
    correctness::no_void_type_return::NoVoidTypeReturn,
    correctness::use_react_async_server_function::UseReactAsyncServerFunction,
    correctness::use_single_js_doc_asterisk::UseSingleJsDocAsterisk,
    performance::no_barrel_file::NoBarrelFile,
    performance::no_dynamic_namespace_import_access::NoDynamicNamespaceImportAccess,
    performance::no_re_export_all::NoReExportAll,
    security::no_secrets::NoSecrets,
    style::no_unused_template_literal::NoUnusedTemplateLiteral,
    style::use_export_type::UseExportType,
    style::use_node_assert_strict::UseNodeAssertStrict,
    suspicious::no_assign_in_expressions::NoAssignInExpressions,
    suspicious::no_duplicate_parameters::NoDuplicateParameters,
    suspicious::no_evolving_types::NoEvolvingTypes,
    suspicious::no_for_in::NoForIn,
    suspicious::no_implicit_any_let::NoImplicitAnyLet,
    suspicious::no_octal_escape::NoOctalEscape,
    suspicious::no_redundant_use_strict::NoRedundantUseStrict,
    suspicious::no_suspicious_semicolon_in_jsx::NoSuspiciousSemicolonInJsx,
    suspicious::use_static_response_methods::UseStaticResponseMethods,
    suspicious::use_strict_mode::UseStrictMode,
}
