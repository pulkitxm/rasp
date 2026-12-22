use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Defs, Kind::Send, Kind::Csend, Kind::Begin, Kind::Def],
    autocorrect: true,
    ..CopDef::new("Layout/ClosingParenthesisIndentation")
};
