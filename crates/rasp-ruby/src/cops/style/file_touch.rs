use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["open"],
    autocorrect: true,
    ..CopDef::new("Style/FileTouch")
};
