use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    autocorrect: true,
    incompatible: &[
        "Layout/MultilineMethodCallBraceLayout",
        "Style/RaiseArgs",
        "Style/TrailingCommaInArguments",
    ],
    ..CopDef::new("Layout/HeredocArgumentClosingParenthesis")
};
