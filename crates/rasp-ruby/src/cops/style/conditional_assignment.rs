use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Send,
        Kind::Masgn,
        Kind::OrAsgn,
        Kind::AndAsgn,
        Kind::Case,
        Kind::CaseMatch,
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Casgn,
        Kind::Gvasgn,
        Kind::Cvasgn,
        Kind::OpAsgn,
        Kind::If,
    ],
    autocorrect: true,
    incompatible: &["Style/MethodCallWithArgsParentheses"],
    ..CopDef::new("Style/ConditionalAssignment")
};
