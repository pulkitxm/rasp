use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Block,
        Kind::For,
        Kind::While,
        Kind::Until,
    ],
    autocorrect: true,
    incompatible: &["Style/SafeNavigation"],
    ..CopDef::new("Style/Next")
};
