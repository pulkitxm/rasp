use biome_analyze::context::RuleContext;
use biome_analyze::{Ast, Rule, RuleDiagnostic, RuleSource, declare_lint_rule};
use biome_aria_metadata::{is_valid_country, is_valid_language, is_valid_script};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_html_syntax::T;
use biome_html_syntax::element_ext::AnyHtmlTagElement;
use biome_rowan::TextRange;
use biome_rule_options::use_valid_lang::UseValidLangOptions;

declare_lint_rule! {
    /// Require a supported language tag on the `<html>` element.
    ///
    /// For static values, the rule accepts a language code such as `en`, optionally followed by a
    /// script or region (`zh-Hant` or `en-GB`), or by both (`zh-Hant-TW`). Tags with additional
    /// variants or extensions are outside the supported subset and are reported. Dynamic values are
    /// not evaluated.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```html,expect_diagnostic
    /// <html lang="lorem" />
    /// ```
    ///
    /// ```html,expect_diagnostic
    /// <html lang="en-babab" />
    /// ```
    ///
    /// ```html,expect_diagnostic
    /// <html lang="en-GB-typo" />
    /// ```
    ///
    /// ### Valid
    ///
    /// ```html
    /// <html lang="en-GB" />
    /// ```
    pub UseValidLang {
        version: "2.4.0",
        name: "useValidLang",
        language: "html",
        sources: &[RuleSource::EslintJsxA11y("lang").inspired()],
        recommended: true,
        severity: Severity::Error,
    }
}

enum InvalidKind {
    Language,
    Country,
    Script,
    Value,
}

pub struct UseValidLangState {
    invalid_kind: InvalidKind,
    attribute_range: TextRange,
}

impl Rule for UseValidLang {
    type Query = Ast<AnyHtmlTagElement>;
    type State = UseValidLangState;
    type Signals = Option<Self::State>;
    type Options = UseValidLangOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();

        if node.tag_name_kind().is_none_or(|tag| tag != T![html]) {
            return None;
        }

        let attribute = node.find_attribute_or_vue_binding("lang")?;
        let attribute_static_value = attribute.as_static_value()?;
        let attribute_text = attribute_static_value.text();
        if attribute_text.trim().is_empty() {
            return None;
        }
        Some(UseValidLangState {
            attribute_range: attribute_static_value.range(),
            invalid_kind: fault(attribute_text)?,
        })
    }

    fn diagnostic(_ctx: &RuleContext<Self>, state: &Self::State) -> Option<RuleDiagnostic> {
        let mut diagnostic = RuleDiagnostic::new(
            rule_category!(),
            state.attribute_range,
            markup! {
                "Provide a valid value for the "<Emphasis>"lang"</Emphasis>" attribute."
            },
        )
        .note(markup! {
            "Screen readers use the language to choose how to pronounce the text. An invalid value can make them read the content with the wrong voice."
        });
        diagnostic = match state.invalid_kind {
            InvalidKind::Language => {
                let languages = biome_aria_metadata::languages();
                let languages = if languages.len() > 15 {
                    &languages[..15]
                } else {
                    languages
                };

                diagnostic.footer_list("Some of valid languages:", languages)
            }
            InvalidKind::Country => {
                let countries = biome_aria_metadata::countries();
                let countries = if countries.len() > 15 {
                    &countries[..15]
                } else {
                    countries
                };

                diagnostic.footer_list("Some of valid countries:", countries)
            }
            InvalidKind::Script => {
                let scripts = biome_aria_metadata::scripts();
                let scripts = if scripts.len() > 15 {
                    &scripts[..15]
                } else {
                    scripts
                };

                diagnostic.footer_list("Some of valid scripts:", scripts)
            }
            InvalidKind::Value => diagnostic.note(markup! {
                "Use a valid language tag, for example "<Emphasis>"en"</Emphasis>" or "<Emphasis>"en-US"</Emphasis>"."
            }),
        };
        Some(diagnostic)
    }
}

fn fault(tag: &str) -> Option<InvalidKind> {
    let tag = tag.to_ascii_lowercase();
    let is_letters = |part: &str| part.bytes().all(|byte| byte.is_ascii_alphabetic());
    let mut parts = tag.split('-').peekable();
    let language = parts.next().unwrap_or_default();
    if matches!(language, "x" | "i") && parts.peek().is_some() {
        return None;
    }
    let is_known = is_valid_language(language) || (language.len() == 3 && is_letters(language));
    if !is_known {
        return Some(InvalidKind::Language);
    }
    while parts
        .next_if(|part| part.len() == 3 && is_letters(part))
        .is_some()
    {}
    if let Some(script) = parts.next_if(|part| part.len() == 4 && is_letters(part))
        && !is_valid_script(&with_capital(script))
    {
        return Some(InvalidKind::Script);
    }
    if let Some(country) = parts.next_if(|part| part.len() == 2 && is_letters(part))
        && !is_valid_country(&country.to_ascii_uppercase())
    {
        return Some(InvalidKind::Country);
    }
    _ = parts.next_if(|part| part.len() == 3 && part.bytes().all(|byte| byte.is_ascii_digit()));
    for part in parts {
        let starts_with_digit = part.starts_with(|first: char| first.is_ascii_digit());
        match part.len() {
            1 => return None,
            4 if starts_with_digit => {}
            5..=8 => {}
            _ => return Some(InvalidKind::Value),
        }
    }
    None
}

fn with_capital(script: &str) -> String {
    let (first, rest) = script.split_at(1);
    format!("{}{rest}", first.to_ascii_uppercase())
}
