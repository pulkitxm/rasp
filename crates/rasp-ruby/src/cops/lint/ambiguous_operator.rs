use crate::cop::CopDef;

pub static COP: CopDef = CopDef {
    ported: false,
    autocorrect: true,
    incompatible: &["Naming/BlockForwarding", "Style/ArgumentsForwarding"],
    ..CopDef::new("Lint/AmbiguousOperator")
};
