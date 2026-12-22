use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Begin,
        Kind::Kwbegin,
        Kind::Ensure,
        Kind::Block,
    ],
    autocorrect: true,
    ..CopDef::new("Lint/Void")
};
