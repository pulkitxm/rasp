use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend, Kind::Hash],
    autocorrect: true,
    ..CopDef::new("Layout/FirstHashElementIndentation")
};
