use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["expand_path", "dirname"],
    min_ruby: 20,
    autocorrect: true,
    ..CopDef::new("Style/Dir")
};
