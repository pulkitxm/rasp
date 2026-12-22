use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Module,
        Kind::Sclass,
        Kind::Itblock,
        Kind::Numblock,
        Kind::Begin,
        Kind::Class,
        Kind::Block,
    ],
    autocorrect: true,
    ..CopDef::new("Lint/UselessAccessModifier")
};
