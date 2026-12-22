use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["dirname"],
    min_ruby: 31,
    autocorrect: true,
    ..CopDef::new("Style/NestedFileDirname")
};
