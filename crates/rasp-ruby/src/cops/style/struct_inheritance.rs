use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Class],
    autocorrect: true,
    incompatible: &["Style/MethodCallWithArgsParentheses"],
    ..CopDef::new("Style/StructInheritance")
};
