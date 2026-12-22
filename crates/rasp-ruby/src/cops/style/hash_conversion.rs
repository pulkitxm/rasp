use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["[]"],
    autocorrect: true,
    incompatible: &["Style/MethodCallWithArgsParentheses"],
    ..CopDef::new("Style/HashConversion")
};
