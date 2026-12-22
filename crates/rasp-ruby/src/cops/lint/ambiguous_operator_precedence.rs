use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::And],
    methods: &[
        "**", "*", "/", "%", "+", "-", "<<", ">>", "&", "|", "^", "&&", "||",
    ],
    autocorrect: true,
    incompatible: &["Style/LineEndConcatenation"],
    ..CopDef::new("Lint/AmbiguousOperatorPrecedence")
};
