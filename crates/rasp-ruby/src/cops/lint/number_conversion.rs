use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    autocorrect: true,
    incompatible: &[
        "Style/MethodCallWithArgsParentheses",
        "Style/NestedParenthesizedCalls",
    ],
    ..CopDef::new("Lint/NumberConversion")
};
