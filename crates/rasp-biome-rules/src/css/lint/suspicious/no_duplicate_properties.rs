use biome_analyze::{Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule};
use biome_console::markup;
use biome_css_syntax::{CssDeclaration, CssDeclarationOrRuleList, CssKeyframesAtRule};
use biome_diagnostics::Severity;
use biome_rowan::{AstNode, TextRange, TokenText};
use biome_rule_options::no_duplicate_properties::NoDuplicatePropertiesOptions;
use rustc_hash::FxHashMap;
use std::collections::hash_map::Entry;

use crate::css::fallback::{is_fallback, takes_utility_value, without_prefix};
use crate::css::services::semantic::Semantic;

declare_lint_rule! {
    /// Disallow duplicate properties within declaration blocks.
    ///
    /// This rule checks the declaration blocks for duplicate properties. It ignores custom properties and declarations inside `@keyframes` blocks.
    ///
    /// Two declarations of a property that stand next to each other are a fallback for older
    /// browsers, and not reported, when the second value has more parts or a newer unit, function
    /// or keyword, or when the first one is for a single browser. A newer value before an older one
    /// is reported. The same property with the prefix of a browser can stand between them.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```css,expect_diagnostic
    /// a {
    ///   color: pink;
    ///   color: orange;
    /// }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```css
    /// a {
    ///   color: pink;
    ///   background: orange;
    /// }
    /// ```
    ///
    /// ```css
    /// a {
    ///   height: 100vh;
    ///   height: 100dvh;
    /// }
    /// ```
    ///
    pub NoDuplicateProperties {
        version: "1.9.4",
        name: "noDuplicateProperties",
        language: "css",
        recommended: true,
        severity: Severity::Error,
        sources: &[RuleSource::Stylelint("declaration-block-no-duplicate-properties").same()],
    }
}

impl Rule for NoDuplicateProperties {
    type Query = Semantic<CssDeclarationOrRuleList>;
    type State = (TextRange, (TextRange, TokenText));
    type Signals = Box<[Self::State]>;
    type Options = NoDuplicatePropertiesOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();
        let model = ctx.model();

        let declarations = model.get_declarations_by_range(node.range());

        let mut seen: FxHashMap<TokenText, TextRange> = FxHashMap::default();
        let mut streak: Vec<(TokenText, CssDeclaration)> = Vec::new();
        let mut duplicates = Vec::new();

        for declaration in declarations.iter().filter(|declaration| {
            declaration
                .declaration()
                .syntax()
                .parent()
                .and_then(|parent| parent.parent())
                .as_ref()
                == Some(node.syntax())
        }) {
            let prop = declaration.property();
            let Ok(prop_name) = prop.value() else {
                continue;
            };
            let prop_range = prop.range();

            let is_custom_property = prop_name.text().starts_with("--");

            if is_custom_property {
                continue;
            }

            // We skip this declaration if it's inside a keyframes block.
            if prop
                .syntax()
                .ancestors()
                .skip(1)
                .any(|node| CssKeyframesAtRule::can_cast(node.kind()))
            {
                continue;
            }

            let declaration = declaration.declaration();
            let is_same_property = |(name, _): &(TokenText, CssDeclaration)| {
                without_prefix(name.text()) == without_prefix(prop_name.text())
            };
            if !streak.last().is_some_and(is_same_property) {
                streak.clear();
            }
            match seen.entry(prop_name.clone()) {
                Entry::Occupied(entry) => {
                    let is_deliberate = streak
                        .iter()
                        .rfind(|(name, _)| *name == prop_name)
                        .is_some_and(|(_, before)| is_fallback(before, &declaration));
                    if !is_deliberate && !takes_utility_value(&declaration) {
                        duplicates.push((*entry.get(), (prop_range, prop_name.clone())));
                    }
                }
                Entry::Vacant(entry) => {
                    entry.insert(prop_range);
                }
            }
            streak.push((prop_name, declaration));
        }

        duplicates.into_boxed_slice()
    }

    fn diagnostic(_: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let (first_occurrence_range, (duplicate_range, duplicate_property_name)) = state;
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                duplicate_range,
                markup! {
                    "Duplicate properties can lead to unexpected behavior and may override previous declarations unintentionally."
                },
            )
            .detail(first_occurrence_range, markup! {
                <Emphasis>{duplicate_property_name.text()}</Emphasis> " is already defined here."
            })
            .note(markup! {
                "Remove or rename the duplicate property to ensure consistent styling."
            }),
        )
    }
}
