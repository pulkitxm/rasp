use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Until,
        Kind::Or,
        Kind::And,
        Kind::WhilePost,
        Kind::UntilPost,
        Kind::If,
        Kind::While,
    ],
    autocorrect: true,
    incompatible: &[
        "Style/MethodCallWithArgsParentheses",
        "Style/ReturnNil",
        "Style/ReturnNilInPredicateMethodDefinition",
    ],
    ..CopDef::new("Style/AndOr")
};
