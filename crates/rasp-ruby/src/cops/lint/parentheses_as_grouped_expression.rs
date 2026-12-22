use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    autocorrect: true,
    incompatible: &["Style/RedundantParentheses"],
    ..CopDef::new("Lint/ParenthesesAsGroupedExpression")
};
