use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &[
        "attr",
        "clone",
        "dup",
        "exists?",
        "freeze",
        "gethostbyaddr",
        "gethostbyname",
        "iterator?",
    ],
    autocorrect: true,
    ..CopDef::new("Lint/DeprecatedClassMethods")
};
