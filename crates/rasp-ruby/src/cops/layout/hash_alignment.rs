use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Send,
        Kind::Csend,
        Kind::Hash,
        Kind::Super,
        Kind::Yield,
    ],
    autocorrect: true,
    ..CopDef::new("Layout/HashAlignment")
};
