use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Defs,
        Kind::Until,
        Kind::If,
        Kind::Kwbegin,
        Kind::Case,
        Kind::CaseMatch,
        Kind::Def,
        Kind::While,
        Kind::Block,
    ],
    autocorrect: true,
    incompatible: &[
        "Style/TrailingCommaInArguments",
        "Style/TrailingCommaInArrayLiteral",
        "Style/TrailingCommaInHashLiteral",
    ],
    ..CopDef::new("Style/RedundantBegin")
};
