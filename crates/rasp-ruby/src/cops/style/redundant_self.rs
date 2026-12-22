use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Defs,
        Kind::Send,
        Kind::Block,
        Kind::If,
        Kind::Masgn,
        Kind::OrAsgn,
        Kind::AndAsgn,
        Kind::Args,
        Kind::Blockarg,
        Kind::Resbody,
        Kind::InPattern,
        Kind::Lvasgn,
        Kind::Def,
        Kind::OpAsgn,
        Kind::While,
        Kind::Until,
    ],
    autocorrect: true,
    incompatible: &["Layout/DotPosition"],
    ..CopDef::new("Style/RedundantSelf")
};
