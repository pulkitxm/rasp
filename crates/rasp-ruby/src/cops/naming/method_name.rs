use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Defs, Kind::Send, Kind::Alias, Kind::Def],
    methods: &[
        "define_method",
        "define_singleton_method",
        "new",
        "define",
        "alias_method",
        "attr",
        "attr_reader",
        "attr_writer",
        "attr_accessor",
    ],
    ..CopDef::new("Naming/MethodName")
};
