use crate::cop::CopDef;

pub static COP: CopDef = CopDef {
    ported: false,
    autocorrect: true,
    incompatible: &[
        "Style/MethodCallWithArgsParentheses",
        "Style/RescueModifier",
    ],
    ..CopDef::new("Lint/UselessAssignment")
};
