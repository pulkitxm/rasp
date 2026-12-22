use crate::cop::CopDef;

pub static COP: CopDef = CopDef {
    ported: false,
    autocorrect: true,
    incompatible: &["Layout/RedundantLineBreak", "Style/SelfAssignment"],
    ..CopDef::new("Layout/ExtraSpacing")
};
