use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Restarg,
        Kind::Lvasgn,
        Kind::Arg,
        Kind::Blockarg,
        Kind::Kwarg,
        Kind::Optarg,
        Kind::Kwoptarg,
        Kind::Kwrestarg,
    ],
    ..CopDef::new("Style/ItAssignment")
};
