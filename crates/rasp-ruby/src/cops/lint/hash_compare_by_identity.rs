use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Csend, Kind::Send],
    methods: &["key?", "has_key?", "fetch", "[]", "[]="],
    ..CopDef::new("Lint/HashCompareByIdentity")
};
