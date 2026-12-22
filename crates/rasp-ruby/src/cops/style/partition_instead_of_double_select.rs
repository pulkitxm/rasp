use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Send,
        Kind::Csend,
        Kind::Block,
    ],
    methods: &["select", "filter", "find_all", "reject"],
    autocorrect: true,
    ..CopDef::new("Style/PartitionInsteadOfDoubleSelect")
};
