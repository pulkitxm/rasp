use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["has_key?", "has_value?", "key?", "value?"],
    autocorrect: true,
    ..CopDef::new("Style/PreferredHashMethods")
};
