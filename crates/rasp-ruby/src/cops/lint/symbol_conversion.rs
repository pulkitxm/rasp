use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Sym, Kind::Send, Kind::Hash],
    methods: &["to_sym", "intern"],
    autocorrect: true,
    ..CopDef::new("Lint/SymbolConversion")
};
