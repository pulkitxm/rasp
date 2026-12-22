use crate::cop::CopDef;

pub static COP: CopDef = CopDef {
    ported: false,
    autocorrect: true,
    incompatible: &["Style/RedundantInterpolation"],
    ..CopDef::new("Style/LineEndConcatenation")
};
