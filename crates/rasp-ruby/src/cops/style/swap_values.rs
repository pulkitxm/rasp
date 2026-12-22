use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Cvasgn,
        Kind::Gvasgn,
        Kind::Casgn,
    ],
    autocorrect: true,
    ..CopDef::new("Style/SwapValues")
};
