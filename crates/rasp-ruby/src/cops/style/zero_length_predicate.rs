use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["size", "length"],
    autocorrect: true,
    make: |_| Box::new(ZeroLengthPredicate),
    ..CopDef::new("Style/ZeroLengthPredicate")
};

struct ZeroLengthPredicate;

crate::patterns! {
    ZERO_PREDICATE = r"(call (call (...) {:length :size}) :zero?)";
    ZERO_COMPARISON = r"{
        (call (call (...) {:length :size}) :== (int 0))
        (call (int 0) :== (call (...) {:length :size}))
        (call (call (...) {:length :size}) :< (int 1))
        (call (int 1) :> (call (...) {:length :size}))}";
    NONZERO_COMPARISON = r"{
        (call (call (...) {:length :size}) {:> :!=} (int 0))
        (call (int 0) {:< :!=} (call (...) {:length :size}))}";
    ZERO_LENGTH = r"{
        (send $(call _ _) :== (int 0))
        (send (int 0) :== $(call _ _))
        (send $(call _ _) :< (int 1))
        (send (int 1) :> $(call _ _))}";
    OTHER_LENGTH = r"{(call $(call _ _) _ _) (call _ _ $(call _ _))}";
    NON_POLYMORPHIC = r"{
        (send (send (send (const {nil? cbase} :File) :stat _) ...) ...)
        (send (send (send (const {nil? cbase} {:File :Tempfile :StringIO}) {:new :open} ...) ...) ...)
        (send (send (send (const (const {nil? cbase} :File) :Stat) :new ...) ...) ...)}";
}

fn replacement(comparison: Node<'_>) -> Option<String> {
    let (negation, length) = match ZERO_LENGTH.captures(comparison) {
        Some(found) => ("", found.first()?.node()?),
        None => ("!", OTHER_LENGTH.captures(comparison)?.first()?.node()?),
    };
    Some(format!(
        "{negation}{}{}empty?",
        length.receiver()?.source(),
        length.loc_dot()?.source()
    ))
}

fn operand(node: Node<'_>) -> String {
    node.child(0).int().map_or_else(
        || node.method_name().to_owned(),
        |number| number.to_string(),
    )
}

fn check_comparison<'a>(cx: &Cx<'a>, comparison: Node<'a>, prefer: &str) {
    let (Some(left), Some(right), Some(replacement)) = (
        comparison.receiver(),
        comparison.first_argument(),
        replacement(comparison),
    ) else {
        cx.abort();
        return;
    };
    let message = format!(
        "Use `{prefer}` instead of `{} {} {}`.",
        operand(left),
        comparison.method_name(),
        operand(right)
    );
    cx.add(comparison, message, |fix| {
        fix.replace(comparison, replacement);
    });
}

impl<'a> Cop<'a> for ZeroLengthPredicate {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(parent) = node.parent().filter(|parent| parent.is_call()) else {
            return;
        };
        if ZERO_PREDICATE.matches(parent) {
            if let Some(selector) = node.loc_selector()
                && !NON_POLYMORPHIC.matches(parent)
            {
                let range = selector.with_end(parent.end_pos());
                let message = format!("Use `empty?` instead of `{}`.", range.source());
                cx.add(range, message, |fix| fix.replace(range, "empty?"));
            }
        } else if ZERO_COMPARISON.matches(parent) {
            if !NON_POLYMORPHIC.matches(parent) {
                check_comparison(cx, parent, "empty?");
            }
        } else if node.is(Kind::Send)
            && NONZERO_COMPARISON.matches(parent)
            && !NON_POLYMORPHIC.matches(parent)
        {
            check_comparison(cx, parent, "!empty?");
        }
    }
}
