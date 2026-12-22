use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend, Kind::Super],
    autocorrect: true,
    incompatible: &["Layout/ArgumentAlignment", "Layout/HashAlignment"],
    ..CopDef::new("Layout/FirstArgumentIndentation")
};
