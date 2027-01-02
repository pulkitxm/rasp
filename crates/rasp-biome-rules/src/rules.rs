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
        #[cfg(test)]
        pub(crate) const NAMES: &[&str] = &[
            $(<crate::lint::$group::$file::$rule as RuleMeta>::METADATA.name,)*
        ];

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
    a11y::no_autofocus::NoAutofocus,
    a11y::no_noninteractive_element_interactions::NoNoninteractiveElementInteractions,
    a11y::no_redundant_roles::NoRedundantRoles,
    a11y::no_svg_without_title::NoSvgWithoutTitle,
    a11y::use_anchor_content::UseAnchorContent,
    a11y::use_focusable_interactive::UseFocusableInteractive,
    a11y::use_heading_content::UseHeadingContent,
    a11y::use_semantic_elements::UseSemanticElements,
    complexity::no_banned_types::NoBannedTypes,
    complexity::no_excessive_nested_callbacks::NoExcessiveNestedCallbacks,
    complexity::no_flat_map_identity::NoFlatMapIdentity,
    complexity::no_redundant_default_export::NoRedundantDefaultExport,
    complexity::no_this_in_static::NoThisInStatic,
    complexity::no_unnecessary_template_expression::NoUnnecessaryTemplateExpression,
    complexity::no_useless_continue::NoUselessContinue,
    complexity::no_useless_fragments::NoUselessFragments,
    complexity::no_useless_string_raw::NoUselessStringRaw,
    complexity::no_useless_undefined_initialization::NoUselessUndefinedInitialization,
    complexity::use_array_some::UseArraySome,
    complexity::use_arrow_function::UseArrowFunction,
    complexity::use_literal_keys::UseLiteralKeys,
    complexity::use_math_min_max::UseMathMinMax,
    complexity::use_optional_chain::UseOptionalChain,
    complexity::use_simple_number_keys::UseSimpleNumberKeys,
    complexity::use_while::UseWhile,
    correctness::no_component_hook_factories::NoComponentHookFactories,
    correctness::no_global_dirname_filename::NoGlobalDirnameFilename,
    correctness::no_inner_declarations::NoInnerDeclarations,
    correctness::no_invalid_builtin_instantiation::NoInvalidBuiltinInstantiation,
    correctness::no_invalid_use_before_declaration::NoInvalidUseBeforeDeclaration,
    correctness::no_next_async_client_component::NoNextAsyncClientComponent,
    correctness::no_private_imports::NoPrivateImports,
    correctness::no_process_global::NoProcessGlobal,
    correctness::no_render_return_value::NoRenderReturnValue,
    correctness::no_string_case_mismatch::NoStringCaseMismatch,
    correctness::no_undeclared_dependencies::NoUndeclaredDependencies,
    correctness::no_unsafe_optional_chaining::NoUnsafeOptionalChaining,
    correctness::no_void_type_return::NoVoidTypeReturn,
    correctness::use_exhaustive_dependencies::UseExhaustiveDependencies,
    correctness::use_import_extensions::UseImportExtensions,
    correctness::use_json_import_attributes::UseJsonImportAttributes,
    correctness::use_jsx_key_in_iterable::UseJsxKeyInIterable,
    correctness::use_react_async_server_function::UseReactAsyncServerFunction,
    correctness::use_single_js_doc_asterisk::UseSingleJsDocAsterisk,
    nursery::no_double_comparison::NoDoubleComparison,
    nursery::no_implied_eval::NoImpliedEval,
    nursery::no_path_concat::NoPathConcat,
    nursery::use_bigint_literals::UseBigintLiterals,
    nursery::use_lowercase_test_title::UseLowercaseTestTitle,
    nursery::use_valid_test_title::UseValidTestTitle,
    performance::no_accumulating_spread::NoAccumulatingSpread,
    performance::no_barrel_file::NoBarrelFile,
    performance::no_delete::NoDelete,
    performance::no_dynamic_namespace_import_access::NoDynamicNamespaceImportAccess,
    performance::no_re_export_all::NoReExportAll,
    security::no_blank_target::NoBlankTarget,
    security::no_script_url::NoScriptUrl,
    security::no_secrets::NoSecrets,
    style::no_process_env::NoProcessEnv,
    style::no_restricted_globals::NoRestrictedGlobals,
    style::no_unused_template_literal::NoUnusedTemplateLiteral,
    style::no_useless_else::NoUselessElse,
    style::use_array_literals::UseArrayLiterals,
    style::use_error_cause::UseErrorCause,
    style::use_export_type::UseExportType,
    style::use_filenaming_convention::UseFilenamingConvention,
    style::use_node_assert_strict::UseNodeAssertStrict,
    style::use_number_namespace::UseNumberNamespace,
    style::use_template::UseTemplate,
    suspicious::no_array_index_key::NoArrayIndexKey,
    suspicious::no_assign_in_expressions::NoAssignInExpressions,
    suspicious::no_confusing_void_type::NoConfusingVoidType,
    suspicious::no_deprecated_imports::NoDeprecatedImports,
    suspicious::no_duplicate_parameters::NoDuplicateParameters,
    suspicious::no_duplicate_test_hooks::NoDuplicateTestHooks,
    suspicious::no_empty_interface::NoEmptyInterface,
    suspicious::no_evolving_types::NoEvolvingTypes,
    suspicious::no_focused_tests::NoFocusedTests,
    suspicious::no_for_in::NoForIn,
    suspicious::no_global_is_finite::NoGlobalIsFinite,
    suspicious::no_global_is_nan::NoGlobalIsNan,
    suspicious::no_implicit_any_let::NoImplicitAnyLet,
    suspicious::no_octal_escape::NoOctalEscape,
    suspicious::no_parameters_only_used_in_recursion::NoParametersOnlyUsedInRecursion,
    suspicious::no_redeclare::NoRedeclare,
    suspicious::no_redundant_use_strict::NoRedundantUseStrict,
    suspicious::no_skipped_tests::NoSkippedTests,
    suspicious::no_suspicious_semicolon_in_jsx::NoSuspiciousSemicolonInJsx,
    suspicious::no_undeclared_env_vars::NoUndeclaredEnvVars,
    suspicious::use_iterable_callback_return::UseIterableCallbackReturn,
    suspicious::use_static_response_methods::UseStaticResponseMethods,
    suspicious::use_strict_mode::UseStrictMode,
}
