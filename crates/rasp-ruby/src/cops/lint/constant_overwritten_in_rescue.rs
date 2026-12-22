use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Resbody],
    autocorrect: true,
    incompatible: &[
        "Naming/RescuedExceptionsVariableName",
        "Style/RescueStandardError",
    ],
    ..CopDef::new("Lint/ConstantOverwrittenInRescue")
};
