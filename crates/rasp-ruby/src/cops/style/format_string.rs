use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["format", "sprintf", "%"],
    autocorrect: true,
    ..CopDef::new("Style/FormatString")
};
