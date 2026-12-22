use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Send,
        Kind::Csend,
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Cvasgn,
        Kind::Gvasgn,
    ],
    autocorrect: true,
    ..CopDef::new("Style/RedundantSelfAssignment")
};
