use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["new", "compile"],
    autocorrect: true,
    ..CopDef::new("Style/RedundantRegexpConstructor")
};
