use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Cvasgn,
        Kind::Gvasgn,
        Kind::OrAsgn,
        Kind::Casgn,
        Kind::OpAsgn,
    ],
    ..CopDef::new("Lint/NoReturnInBeginEndBlocks")
};
