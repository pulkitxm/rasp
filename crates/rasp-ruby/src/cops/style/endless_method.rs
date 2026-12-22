use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Defs, Kind::Def],
    min_ruby: 30,
    autocorrect: true,
    incompatible: &[
        "Lint/LiteralAsCondition",
        "Lint/UselessTimes",
        "Style/GuardClause",
        "Style/IdenticalConditionalBranches",
        "Style/IfUnlessModifier",
        "Style/MethodCallWithArgsParentheses",
        "Style/MethodDefParentheses",
        "Style/RaiseArgs",
        "Style/WhileUntilModifier",
    ],
    ..CopDef::new("Style/EndlessMethod")
};
