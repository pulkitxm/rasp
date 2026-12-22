use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend, Kind::Const],
    autocorrect: true,
    ..CopDef::new("Layout/SpaceAroundMethodCallOperator")
};
