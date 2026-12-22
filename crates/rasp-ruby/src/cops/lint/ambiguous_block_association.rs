use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Send,
        Kind::Csend,
        Kind::Block,
    ],
    autocorrect: true,
    incompatible: &["Style/AndOr"],
    ..CopDef::new("Lint/AmbiguousBlockAssociation")
};
