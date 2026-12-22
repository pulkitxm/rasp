use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Hash, Kind::Send, Kind::Array],
    methods: &["[]"],
    ..CopDef::new("Metrics/CollectionLiteralLength")
};
