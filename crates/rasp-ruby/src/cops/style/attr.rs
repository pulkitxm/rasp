use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["attr"],
    autocorrect: true,
    ..CopDef::new("Style/Attr")
};
