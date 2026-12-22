use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["to_enum", "enum_for"],
    ..CopDef::new("Lint/ToEnumArguments")
};
