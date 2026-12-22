use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Defs,
        Kind::Block,
        Kind::Def,
        Kind::If,
    ],
    autocorrect: true,
    incompatible: &["Style/MissingElse"],
    ..CopDef::new("Style/GuardClause")
};
