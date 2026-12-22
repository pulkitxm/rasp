mod complexity;
mod coupling;
mod exceptions;
mod extension;
mod finals;
mod initializers;
mod order;
mod types;
mod visibility;

use super::super::{Build, Check};

pub(in super::super) const CHECKS: &[(&str, Build)] = &[
    ("AvoidDoubleBraceInitialization", initializers::double_brace),
    (
        "AvoidNoArgumentSuperConstructorCall",
        initializers::plain_super_call,
    ),
    ("BooleanExpressionComplexity", complexity::operator_count),
    ("ClassDataAbstractionCoupling", coupling::created_classes),
    ("ClassFanOutComplexity", coupling::used_classes),
    ("CyclomaticComplexity", complexity::decision_count),
    ("JavaNCSS", complexity::statement_count),
    ("NPathComplexity", complexity::path_count),
    ("DeclarationOrder", order::declaration_order),
    ("DesignForExtension", extension::design_for_extension),
    ("FinalClass", finals::final_class),
    (
        "HideUtilityClassConstructor",
        types::hide_utility_class_constructor,
    ),
    ("InnerTypeLast", order::inner_type_last),
    ("InterfaceIsType", types::interface_is_type),
    ("MissingCtor", types::missing_ctor),
    ("MutableException", exceptions::mutable_exception),
    ("OneTopLevelClass", types::one_top_level_class),
    ("ThrowsCount", exceptions::throws_count),
    ("VisibilityModifier", visibility::visibility_modifier),
];
