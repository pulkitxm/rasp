use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Module,
        Kind::Sclass,
        Kind::Itblock,
        Kind::Numblock,
        Kind::Send,
        Kind::Class,
        Kind::Block,
    ],
    methods: &["public", "protected", "private", "module_function"],
    autocorrect: true,
    ..CopDef::new("Layout/EmptyLinesAroundAccessModifier")
};
