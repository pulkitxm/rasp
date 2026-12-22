use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["send", "public_send", "__send__"],
    autocorrect: true,
    ..CopDef::new("Lint/SendWithMixinArgument")
};
