use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Resbody, Kind::Ensure],
    autocorrect: true,
    ..CopDef::new("Layout/RescueEnsureAlignment")
};
