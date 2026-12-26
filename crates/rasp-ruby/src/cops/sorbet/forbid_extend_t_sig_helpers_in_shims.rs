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
            message: "Extending T::Sig or T::Helpers in a shim is unnecessary",
        })
    },
    ..CopDef::new("Sorbet/ForbidExtendTSigHelpersInShims")
};

crate::patterns! {
    EXTENSION = r"(send nil? :extend (const (const nil? :T) {:Sig :Helpers}))";
}
