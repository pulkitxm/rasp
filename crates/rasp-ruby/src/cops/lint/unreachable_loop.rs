use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Until,
        Kind::For,
        Kind::WhilePost,
        Kind::UntilPost,
        Kind::While,
        Kind::Block,
    ],
    ..CopDef::new("Lint/UnreachableLoop")
};
