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
    methods: &["!"],
    autocorrect: true,
    incompatible: &["Style/Not", "Style/SymbolProc"],
    ..CopDef::new("Style/InverseMethods")
};
