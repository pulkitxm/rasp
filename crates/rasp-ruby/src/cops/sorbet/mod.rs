mod allow_incompatible_override;
mod assertion;
mod binding_constant_without_type_alias;
mod block_method_definition;
mod buggy_obsolete_strict_memoization;
mod callback_conditionals_binding;
mod capitalized_type_parameters;
mod checked_true_in_signature;
pub(super) mod constant;
mod constants_from_strings;
mod empty_line_after_sig;
mod enforce_sigil_order;
mod enforce_signatures;
mod enforce_single_sigil;
mod enumeration;
mod extension_rule;
mod false_sigil;
mod forbid_comparable_t_enum;
mod forbid_extend_t_sig_helpers_in_shims;
mod forbid_include_const_literal;
mod forbid_mixes_in_class_methods;
mod forbid_rbi_outside_of_allowed_paths;
mod forbid_sig;
mod forbid_sig_with_runtime;
mod forbid_sig_without_runtime;
mod forbid_superclass_const_literal;
mod forbid_t_absurd;
mod forbid_t_any_with_nil;
mod forbid_t_assert_type;
mod forbid_t_bind;
mod forbid_t_bind_in_assignment;
mod forbid_t_cast;
mod forbid_t_collection_instantiation;
mod forbid_t_enum;
mod forbid_t_helpers;
mod forbid_t_let;
mod forbid_t_must;
mod forbid_t_sig;
mod forbid_t_struct;
mod forbid_t_type_alias;
mod forbid_t_unsafe;
mod forbid_t_untyped;
mod forbid_type_aliased_shapes;
mod forbid_untyped_struct_props;
mod forbidden_call;
mod has_sigil;
mod ignore_sigil;
mod implicit_conversion_method;
mod keyword_argument_ordering;
mod lost_comments;
mod memoization;
mod multiple_t_enum_values;
mod obsolete_strict_memoization;
mod property;
pub(super) mod rbs_comment;
mod rbs_syntax;
mod rbs_type;
mod redundant_extend_t_sig;
mod redundant_t_let;
mod redundant_t_let_for_literal;
mod refinement;
mod replacement;
mod runtime_on_failure_depends_on_checked;
mod scope;
mod select_by_is_a;
mod setter_return_type;
mod short_form;
mod sigil;
mod signature;
mod signature_build_order;
mod signature_comment;
mod single_line_rbi_class_module_definitions;
mod strict_sigil;
mod strong_sigil;
mod struct_prop_name;
mod structure;
mod suggestion;
mod true_sigil;
mod type_alias_name;
mod unwrapped_let;
mod valid_gem_version_annotations;
mod valid_sigil;
mod version;
mod void_checked_tests;

use crate::cop::CopDef;

pub(super) static COPS: &[&CopDef] = &[
    &allow_incompatible_override::COP,
    &binding_constant_without_type_alias::COP,
    &block_method_definition::COP,
    &buggy_obsolete_strict_memoization::COP,
    &callback_conditionals_binding::COP,
    &capitalized_type_parameters::COP,
    &checked_true_in_signature::COP,
    &constants_from_strings::COP,
    &empty_line_after_sig::COP,
    &enforce_sigil_order::COP,
    &enforce_signatures::COP,
    &enforce_single_sigil::COP,
    &false_sigil::COP,
    &forbid_comparable_t_enum::COP,
    &forbid_extend_t_sig_helpers_in_shims::COP,
    &forbid_include_const_literal::COP,
    &forbid_mixes_in_class_methods::COP,
    &forbid_rbi_outside_of_allowed_paths::COP,
    &forbid_sig::COP,
    &forbid_sig_with_runtime::COP,
    &forbid_sig_without_runtime::COP,
    &forbid_superclass_const_literal::COP,
    &forbid_t_absurd::COP,
    &forbid_t_any_with_nil::COP,
    &forbid_t_assert_type::COP,
    &forbid_t_bind::COP,
    &forbid_t_bind_in_assignment::COP,
    &forbid_t_cast::COP,
    &forbid_t_collection_instantiation::COP,
    &forbid_t_enum::COP,
    &forbid_t_helpers::COP,
    &forbid_t_let::COP,
    &forbid_t_must::COP,
    &forbid_t_sig::COP,
    &forbid_t_struct::COP,
    &forbid_t_type_alias::COP,
    &forbid_t_unsafe::COP,
    &forbid_t_untyped::COP,
    &forbid_type_aliased_shapes::COP,
    &forbid_untyped_struct_props::COP,
    &has_sigil::COP,
    &ignore_sigil::COP,
    &implicit_conversion_method::COP,
    &keyword_argument_ordering::COP,
    &multiple_t_enum_values::COP,
    &obsolete_strict_memoization::COP,
    &redundant_extend_t_sig::COP,
    &redundant_t_let::COP,
    &redundant_t_let_for_literal::COP,
    &refinement::COP,
    &runtime_on_failure_depends_on_checked::COP,
    &select_by_is_a::COP,
    &setter_return_type::COP,
    &signature_build_order::COP,
    &single_line_rbi_class_module_definitions::COP,
    &strict_sigil::COP,
    &strong_sigil::COP,
    &struct_prop_name::COP,
    &true_sigil::COP,
    &type_alias_name::COP,
    &valid_gem_version_annotations::COP,
    &valid_sigil::COP,
    &void_checked_tests::COP,
];
