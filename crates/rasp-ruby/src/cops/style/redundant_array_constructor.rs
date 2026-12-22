use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["new", "[]", "Array"],
    autocorrect: true,
    incompatible: &["Style/TrailingCommaInArguments"],
    ..CopDef::new("Style/RedundantArrayConstructor")
};
