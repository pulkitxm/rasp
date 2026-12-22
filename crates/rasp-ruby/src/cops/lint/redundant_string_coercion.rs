use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Dstr, Kind::Dsym, Kind::Xstr, Kind::Regexp],
    methods: &["print", "puts", "warn"],
    autocorrect: true,
    ..CopDef::new("Lint/RedundantStringCoercion")
};
