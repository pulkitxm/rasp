use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    autocorrect: true,
    incompatible: &[
        "Style/CollectionQuerying",
        "Style/FloatDivision",
        "Style/HashTransformKeys",
        "Style/HashTransformValues",
        "Style/MapToHash",
        "Style/MapToSet",
        "Style/NilComparison",
        "Style/RedundantFilterChain",
        "Style/RedundantSort",
    ],
    ..CopDef::new("Layout/SingleLineBlockChain")
};
