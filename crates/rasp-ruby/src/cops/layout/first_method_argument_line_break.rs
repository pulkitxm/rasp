use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Super, Kind::Csend, Kind::Send],
    autocorrect: true,
    incompatible: &["Style/MethodCallWithArgsParentheses"],
    ..CopDef::new("Layout/FirstMethodArgumentLineBreak")
};
