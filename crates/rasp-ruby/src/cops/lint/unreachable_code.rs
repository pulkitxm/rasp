use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Begin,
        Kind::Kwbegin,
        Kind::Block,
    ],
    after: &[Kind::Block],
    ..CopDef::new("Lint/UnreachableCode")
};
