use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["include", "extend", "prepend"],
    autocorrect: true,
    ..CopDef::new("Layout/EmptyLinesAfterModuleInclusion")
};
