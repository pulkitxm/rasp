use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    methods: &[
        "class_variables",
        "instance_methods",
        "private_instance_methods",
        "protected_instance_methods",
        "public_instance_methods",
    ],
    autocorrect: true,
    ..CopDef::new("Style/ModuleMemberExistenceCheck")
};
