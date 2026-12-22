use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Csend,
        Kind::AndAsgn,
        Kind::Send,
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Cvasgn,
        Kind::Gvasgn,
        Kind::Masgn,
        Kind::Casgn,
        Kind::OpAsgn,
        Kind::OrAsgn,
    ],
    ..CopDef::new("Lint/AmbiguousAssignment")
};
