use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["public_send", "send", "__send__"],
    autocorrect: true,
    incompatible: &["Layout/MultilineMethodArgumentLineBreaks"],
    ..CopDef::new("Style/SendWithLiteralMethodName")
};
