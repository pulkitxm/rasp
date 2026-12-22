use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["first", "[]", "slice", "at"],
    min_ruby: 24,
    autocorrect: true,
    ..CopDef::new("Style/UnpackFirst")
};
