use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Csend, Kind::Send],
    methods: &[
        "byteindex",
        "byterindex",
        "gsub",
        "gsub!",
        "partition",
        "rpartition",
        "scan",
        "split",
        "start_with?",
        "sub",
        "sub!",
    ],
    autocorrect: true,
    ..CopDef::new("Style/RedundantRegexpArgument")
};
