use biome_analyze::{
    Ast, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_css_syntax::{AnyCssExpression, CssFunction};
use biome_diagnostics::Severity;
use biome_rowan::AstNode;
use biome_rowan::AstSeparatedList;
use biome_rule_options::no_invalid_direction_in_linear_gradient::NoInvalidDirectionInLinearGradientOptions;
use biome_string_case::StrLikeExtension;
use regex::Regex;
use std::sync::LazyLock;

use crate::css::utils::vendor_prefixed;

declare_lint_rule! {
    /// Disallow non-standard directions in linear gradients.
    ///
    /// A gradient direction must be either an angle with a unit, such as `45deg`, or a side or
    /// corner preceded by `to`, such as `to top` or `to bottom right`. Writing only `top` or a
    /// unitless number uses invalid or outdated syntax.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```css,expect_diagnostic
    /// .foo { background: linear-gradient(top, #fff, #000); }
    /// ```
    ///
    /// ```css,expect_diagnostic
    /// .foo { background: linear-gradient(45, #fff, #000); }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```css
    /// .foo { background: linear-gradient(to top, #fff, #000); }
    /// ```
    ///
    /// ```css
    /// .foo { background: linear-gradient(45deg, #fff, #000); }
    /// ```
    ///
    pub NoInvalidDirectionInLinearGradient {
        version: "1.9.0",
        name: "noInvalidDirectionInLinearGradient",
        language: "css",
        recommended: true,
        severity: Severity::Error,
        sources: &[RuleSource::Stylelint("function-linear-gradient-no-nonstandard-direction").same()],
    }
}

// It is necessary to find case-insensitive string.
// Also Check if 'in' is a word boundary.
// For examples,`to top in srgb` is valid but `to top insrgb` is not valid.
// This regex checks if a string consists of a number immediately followed by a unit, with no space between them.
// For examples, `45deg`, `45grad` is valid but `45 deg`, `45de` is not valid.
pub static ANGLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\d.]+(?:deg|grad|rad|turn)$").unwrap());

impl Rule for NoInvalidDirectionInLinearGradient {
    type Query = Ast<CssFunction>;
    type State = AnyCssExpression;
    type Signals = Option<Self::State>;
    type Options = NoInvalidDirectionInLinearGradientOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();
        let node_name = node.name().ok()?.to_trimmed_text();
        let linear_gradient_property = [
            "linear-gradient",
            "-webkit-linear-gradient",
            "-moz-linear-gradient",
            "-o-linear-gradient",
            "-ms-linear-gradient",
        ];
        if !linear_gradient_property.contains(&node_name.to_ascii_lowercase_cow().as_ref()) {
            return None;
        }
        let arguments = node.items();
        let first_expression = arguments.first()?.ok()?;
        let text = first_expression.to_trimmed_string();
        // What `var()` and other functions stand for is not known here.
        if text.contains(['(', '\\']) {
            return None;
        }
        let words: Vec<String> = text
            .split_whitespace()
            .map(str::to_ascii_lowercase)
            .collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let direction = match words.iter().position(|word| *word == "in") {
            Some(color_space) => words.get(..color_space)?,
            None => &words,
        };
        let is_direction = direction.iter().any(|word| side(word).is_some());
        let is_angle = direction
            .first()
            .is_some_and(|word| word.starts_with(|letter: char| letter.is_ascii_digit()));
        let is_valid = match direction {
            _ if !is_direction && !is_angle => true,
            [angle] if is_angle => ANGLE.is_match(angle) || *angle == "0",
            ["to", sides @ ..] => !vendor_prefixed(&node_name) && are_sides(sides),
            sides => vendor_prefixed(&node_name) && are_sides(sides),
        };
        (!is_valid).then_some(first_expression)
    }

    fn diagnostic(ctx: &RuleContext<Self>, node: &Self::State) -> Option<RuleDiagnostic> {
        let span = node.range();
        let has_prefix = vendor_prefixed(&ctx.query().name().ok()?.to_trimmed_text());
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                span,
                markup! {
                    "Unexpected nonstandard direction"
                },
            )
            .note(markup! {
                "Browsers ignore a declaration that contains a direction they do not recognize, so the gradient is not applied."
            })
            .note(
                if has_prefix {
                    markup! {
                        "Use a direction that follows the syntax, such as an angle or a side or corner keyword like "<Emphasis>"top"</Emphasis>" or "<Emphasis>"bottom right"</Emphasis>"."
                    }
                } else {
                    markup! {
                        "Use a direction that follows the syntax, such as an angle or a keyword starting with "<Emphasis>"to"</Emphasis>"."
                    }
                }
            )
            .note(markup! {
                "See "<Hyperlink href="https://developer.mozilla.org/en-US/docs/Web/CSS/gradient/linear-gradient">"MDN web docs"</Hyperlink>" for more details."
            }),
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Axis {
    Horizontal,
    Vertical,
}

fn side(word: &str) -> Option<Axis> {
    match word {
        "left" | "right" => Some(Axis::Horizontal),
        "top" | "bottom" => Some(Axis::Vertical),
        _ => None,
    }
}

fn are_sides(words: &[&str]) -> bool {
    match words {
        [one] => side(one).is_some(),
        [one, other] => {
            let (one, other) = (side(one), side(other));
            one.is_some() && other.is_some() && one != other
        }
        _ => false,
    }
}
