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
    methods: &["then", "yield_self"],
    min_ruby: 26,
    autocorrect: true,
    ..CopDef::new("Style/ObjectThen")
};
