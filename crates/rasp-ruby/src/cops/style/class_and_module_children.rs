use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Module, Kind::Class],
    autocorrect: true,
    incompatible: &["Style/DataInheritance", "Style/StructInheritance"],
    ..CopDef::new("Style/ClassAndModuleChildren")
};
