use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::If],
    autocorrect: true,
    incompatible: &["Style/InverseMethods", "Style/Not"],
    ..CopDef::new("Style/NegatedIfElseCondition")
};
