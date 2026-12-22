mod extension;
mod finals;
mod order;
mod types;
mod visibility;

use super::super::{Build, Check};

pub(in super::super) const CHECKS: &[(&str, Build)] = &[
    ("DeclarationOrder", order::declaration_order),
    ("DesignForExtension", extension::design_for_extension),
    ("FinalClass", finals::final_class),
    (
        "HideUtilityClassConstructor",
        types::hide_utility_class_constructor,
    ),
    ("InnerTypeLast", order::inner_type_last),
    ("InterfaceIsType", types::interface_is_type),
    ("OneTopLevelClass", types::one_top_level_class),
    ("VisibilityModifier", visibility::visibility_modifier),
];
