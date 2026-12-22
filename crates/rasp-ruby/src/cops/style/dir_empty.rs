use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["==", "!=", ">", "empty?", "none?"],
    min_ruby: 24,
    autocorrect: true,
    ..CopDef::new("Style/DirEmpty")
};
