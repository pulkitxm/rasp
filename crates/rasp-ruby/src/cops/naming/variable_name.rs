use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Lvar,
        Kind::Arg,
        Kind::Blockarg,
        Kind::Kwarg,
        Kind::Restarg,
        Kind::Kwrestarg,
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Cvasgn,
        Kind::Optarg,
        Kind::Kwoptarg,
        Kind::Gvasgn,
    ],
    ..CopDef::new("Naming/VariableName")
};
