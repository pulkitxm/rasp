use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Casgn, Kind::Class, Kind::Module],
    ..CopDef::new("Lint/ConstantDefinitionInBlock")
};
