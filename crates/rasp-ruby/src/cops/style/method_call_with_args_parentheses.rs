use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend, Kind::Yield],
    autocorrect: true,
    incompatible: &[
        "Layout/HeredocArgumentClosingParenthesis",
        "Style/NestedParenthesizedCalls",
        "Style/ParenthesesAroundCondition",
        "Style/RedundantParentheses",
        "Style/RescueModifier",
        "Style/TernaryParentheses",
        "Style/TrailingCommaInArguments",
    ],
    ..CopDef::new("Style/MethodCallWithArgsParentheses")
};
