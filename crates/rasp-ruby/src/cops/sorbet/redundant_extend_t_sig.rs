use super::extension_rule::ExtensionRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["extend"],
    autocorrect: true,
    make: |_| {
        Box::new(ExtensionRule {
            is_unnecessary: |node| EXTENSION.matches(node),
            message: "Do not redundantly `extend T::Sig` when it is already included in all modules.",
        })
    },
    ..CopDef::new("Sorbet/RedundantExtendTSig")
};

crate::patterns! {
    EXTENSION = r"(send _ :extend (const (const {nil? cbase} :T) :Sig))";
}
