use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Sclass, Kind::Class],
    autocorrect: true,
    incompatible: &[
        "Layout/EmptyLines",
        "Layout/EmptyLinesAroundAccessModifier",
        "Layout/EmptyLinesAroundClassBody",
        "Style/AccessModifierDeclarations",
        "Style/BisectedAttrAccessor",
        "Style/RedundantInitialize",
    ],
    ..CopDef::new("Layout/ClassStructure")
};
