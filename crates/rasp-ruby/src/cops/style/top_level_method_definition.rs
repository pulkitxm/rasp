use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Defs,
        Kind::Send,
        Kind::Def,
        Kind::Block,
    ],
    methods: &["define_method"],
    ..CopDef::new("Style/TopLevelMethodDefinition")
};
