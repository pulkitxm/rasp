use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::If],
    autocorrect: true,
    incompatible: &["Style/NegatedIf", "Style/NegatedUnless"],
    ..CopDef::new("Style/SoleNestedConditional")
};
