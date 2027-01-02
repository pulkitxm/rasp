use std::collections::{HashMap, HashSet};

use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_css_syntax::{
    AnyCssAtRule, AnyCssRootItem, AnyCssRule, CssImportAtRule, CssRootItemList,
};
use biome_diagnostics::Severity;
use biome_rowan::{AstNode, TextRange};
use biome_rule_options::no_duplicate_at_import_rules::NoDuplicateAtImportRulesOptions;

declare_lint_rule! {
    /// Disallow duplicate `@import` rules.
    ///
    /// Different quote styles and the `url()` form are treated as the same URL. Imports of that URL
    /// are duplicates when either import is unconditional or when their media lists share a
    /// condition. Two imports of the same URL remain valid only when both are conditional and their
    /// media conditions do not overlap.
    /// SCSS load imports are ignored because they don't emit CSS `@import` rules.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```css,expect_diagnostic
    /// @import 'a.css';
    /// @import 'a.css';
    /// ```
    ///
    /// ```css,expect_diagnostic
    /// @import "a.css";
    /// @import 'a.css';
    /// ```
    ///
    /// ```css,expect_diagnostic
    /// @import url('a.css');
    /// @import url('a.css');
    /// ```
    ///
    /// ### Valid
    ///
    /// ```css
    /// @import 'a.css';
    /// @import 'b.css';
    /// ```
    ///
    /// ```css
    /// @import url('a.css') tv;
    /// @import url('a.css') projection;
    /// ```
    ///
    pub NoDuplicateAtImportRules {
        version: "1.8.0",
        name: "noDuplicateAtImportRules",
        language: "css",
        recommended: true,
        severity: Severity::Error,
        sources: &[RuleSource::Stylelint("no-duplicate-at-import-rules").same(), RuleSource::EslintCss("no-duplicate-imports").inspired()],
    }
}

impl Rule for NoDuplicateAtImportRules {
    type Query = Ast<CssRootItemList>;
    type State = TextRange;
    type Signals = Vec<Self::State>;
    type Options = NoDuplicateAtImportRulesOptions;

    fn run(ctx: &RuleContext<Self>) -> Vec<Self::State> {
        let mut seen: HashMap<String, (bool, HashSet<String>)> = HashMap::new();
        let mut found = Vec::new();
        for item in ctx.query() {
            let AnyCssRootItem::AnyCssRule(AnyCssRule::CssAtRule(at_rule)) = item else {
                continue;
            };
            let Ok(AnyCssAtRule::CssImportAtRule(import)) = at_rule.rule() else {
                continue;
            };
            let Some((target, media)) = target_and_media(&import) else {
                continue;
            };
            let Some(before) = seen.get_mut(&target) else {
                seen.insert(target, (media.is_empty(), media));
                continue;
            };
            let (is_everywhere, before) = before;
            let is_same = *is_everywhere && media.is_empty();
            if is_same || media.iter().any(|media| before.contains(media)) {
                found.push(import.range());
            }
            *is_everywhere |= media.is_empty();
            before.extend(media);
        }
        found
    }

    fn diagnostic(_: &RuleContext<Self>, span: &Self::State) -> Option<RuleDiagnostic> {
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                span,
                markup! {
                    "Each "<Emphasis>"@import"</Emphasis>" should be unique unless the media queries or the layer differ."
                },
            )
            .note(markup! {
                "Importing the same stylesheet more than once is redundant and can cause an extra request."
            })
            .note(markup! {
                "Consider removing one of the duplicated imports."
            }),
        )
    }
}

fn target_and_media(import: &CssImportAtRule) -> Option<(String, HashSet<String>)> {
    let url = import.url().ok()?.to_trimmed_text();
    let url = url.text();
    let is_call = url
        .get(..4)
        .is_some_and(|start| start.eq_ignore_ascii_case("url("));
    let url = if is_call {
        url.get(4..)?.trim_end_matches(')')
    } else {
        url
    };
    let url = url.trim().trim_matches(['"', '\'']);
    let layer = import
        .layer()
        .map(|layer| layer.to_trimmed_text().to_string());
    let supports = import
        .supports()
        .map(|supports| supports.to_trimmed_text().to_string());
    let target = format!(
        "{url}\n{}\n{}",
        layer.unwrap_or_default(),
        supports.unwrap_or_default().to_ascii_lowercase()
    );
    let media = import.media().into_iter().filter_map(Result::ok);
    let media = media.map(|media| media.to_trimmed_text().text().to_ascii_lowercase());
    Some((target, media.collect()))
}
