use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::NthRef,
        Kind::When,
        Kind::InPattern,
        Kind::MatchWithLvasgn,
    ],
    after: &[Kind::Send, Kind::Csend],
    methods: &[
        "=~",
        "===",
        "match",
        "grep",
        "gsub",
        "gsub!",
        "sub",
        "sub!",
        "[]",
        "slice",
        "slice!",
        "index",
        "rindex",
        "scan",
        "partition",
        "rpartition",
        "start_with?",
        "end_with?",
    ],
    ..CopDef::new("Lint/OutOfRangeRegexpRef")
};
