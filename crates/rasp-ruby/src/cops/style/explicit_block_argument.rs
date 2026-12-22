use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Yield],
    autocorrect: true,
    incompatible: &[
        "Style/LambdaCall",
        "Style/MethodCallWithArgsParentheses",
        "Style/NestedParenthesizedCalls",
        "Style/TrailingCommaInArguments",
    ],
    ..CopDef::new("Style/ExplicitBlockArgument")
};
