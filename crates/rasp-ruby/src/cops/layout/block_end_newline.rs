use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    autocorrect: true,
    incompatible: &[
        "Lint/AmbiguousBlockAssociation",
        "Style/MethodCallWithArgsParentheses",
        "Style/NestedParenthesizedCalls",
        "Style/TrailingCommaInArguments",
        "Style/TrailingCommaInArrayLiteral",
        "Style/TrailingCommaInHashLiteral",
    ],
    ..CopDef::new("Layout/BlockEndNewline")
};
