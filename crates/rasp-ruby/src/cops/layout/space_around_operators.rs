use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Defs,
        Kind::Send,
        Kind::Lvasgn,
        Kind::Ivasgn,
        Kind::Cvasgn,
        Kind::Gvasgn,
        Kind::Sclass,
        Kind::Pair,
        Kind::Masgn,
        Kind::OrAsgn,
        Kind::AndAsgn,
        Kind::Or,
        Kind::And,
        Kind::MatchAlt,
        Kind::MatchAs,
        Kind::Resbody,
        Kind::MatchPattern,
        Kind::Casgn,
        Kind::Class,
        Kind::Def,
        Kind::OpAsgn,
        Kind::If,
    ],
    autocorrect: true,
    incompatible: &["Style/SelfAssignment"],
    ..CopDef::new("Layout/SpaceAroundOperators")
};
