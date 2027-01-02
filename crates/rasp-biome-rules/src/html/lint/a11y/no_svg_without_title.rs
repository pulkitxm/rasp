use biome_analyze::{Rule, RuleDiagnostic, context::RuleContext, declare_lint_rule};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_html_syntax::{
    AnyHtmlAttribute, AnyHtmlElement, HtmlAttribute, HtmlElement, HtmlElementList, T,
};
use biome_rowan::{AstNode, AstNodeList as _};
use biome_rule_options::no_svg_without_title::NoSvgWithoutTitleOptions;

use crate::html::Aria;
use crate::html::a11y::{
    fills_content, get_truthy_aria_hidden_attribute, has_accessible_name, is_aria_hidden_true,
};

declare_lint_rule! {
    /// Require a supported labeling pattern for non-decorative SVG elements.
    ///
    /// An `<svg>` cannot use the `alt` attribute available to `<img>`. The rule accepts a non-empty
    /// `<title>` as the first child. An SVG with an image role may instead have an `aria-label`
    /// attribute, or an `aria-labelledby` value that matches a child element's `id`. The rule checks
    /// that `aria-label` exists but does not check whether its value is empty.
    ///
    /// Decorative SVGs marked with `aria-hidden="true"` or `role="presentation"` are ignored.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```html,expect_diagnostic
    /// <svg>foo</svg>
    /// ```
    ///
    /// ```html,expect_diagnostic
    /// <svg>
    ///     <title></title>
    ///     <circle />
    /// </svg>
    /// ```
    ///
    /// ```html,expect_diagnostic
    /// <svg role="img" title="title">
    ///     <span id="">foo</span>
    /// </svg>
    /// ```
    ///
    /// ```html,expect_diagnostic
    /// <svg role="img" aria-labelledby="title">
    ///     <span id="title2">foo</span>
    /// </svg>
    /// ```
    ///
    /// ```html,expect_diagnostic
    /// <svg>
    ///     <rect />
    ///     <rect />
    ///     <g>
    ///         <title>foo</title>
    ///         <circle />
    ///         <circle />
    ///     </g>
    /// </svg>
    /// ```
    ///
    /// ```html,expect_diagnostic
    /// <svg role="graphics-symbol"><rect /></svg>
    /// ```
    ///
    /// ### Valid
    ///
    /// ```html
    /// <svg>
    ///     <title>Pass</title>
    ///     <circle />
    /// </svg>
    /// ```
    ///
    /// ```html
    /// <svg role="img" aria-labelledby="title">
    ///     <span id="title">Pass</span>
    /// </svg>
    /// ```
    ///
    /// ```html
    /// <svg role="img" aria-label="title">
    ///     <span id="title">Pass</span>
    /// </svg>
    /// ```
    ///
    /// ```html
    /// <svg role="img" aria-label="">
    ///     <span id="">Pass</span>
    /// </svg>
    /// ```
    ///
    /// ```html
    /// <svg role="graphics-symbol">
    ///     <title>Pass</title>
    ///     <rect />
    /// </svg>
    /// ```
    ///
    /// ```html
    /// <svg aria-hidden="true"><rect /></svg>
    /// ```
    ///
    /// ```html
    /// <svg role="presentation">foo</svg>
    /// ```
    ///
    ///
    /// ## Accessibility guidelines
    /// [Document Structure – SVG 1.1 (Second Edition)](https://www.w3.org/TR/SVG11/struct.html#DescriptionAndTitleElements)
    /// [ARIA: img role - Accessibility | MDN](https://developer.mozilla.org/en-US/docs/Web/Accessibility/ARIA/Roles/img_role)
    /// [Accessible SVGs | CSS-Tricks - CSS-Tricks](https://css-tricks.com/accessible-svgs/)
    /// [Contextually Marking up accessible images and SVGs | scottohara.me](https://www.scottohara.me/blog/2019/05/22/contextual-images-svgs-and-a11y.html)
    /// [Accessible SVGs](https://www.unimelb.edu.au/accessibility/techniques/accessible-svgs)
    ///
    pub NoSvgWithoutTitle {
        version: "2.4.0",
        name: "noSvgWithoutTitle",
        language: "html",
        recommended: true,
        severity: Severity::Error,
    }
}

impl Rule for NoSvgWithoutTitle {
    type Query = Aria<AnyHtmlElement>;
    type State = ();
    type Signals = Option<Self::State>;
    type Options = NoSvgWithoutTitleOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();
        let tag_element = node.clone().as_any_html_tag_element()?;
        if tag_element.tag_name_kind() != Some(T![svg]) {
            return None;
        }

        let mut attributes = tag_element.attributes().iter();
        if is_aria_hidden_true(&tag_element)
            || is_not_shown(node)
            || attributes.any(|attribute| fills_content(&attribute))
        {
            return None;
        }

        // Checks if a `svg` element has a valid `title` element in a childlist
        let html_element = node.as_html_element()?;
        if html_element.opening_element().is_ok()
            && has_valid_title_element(&html_element.children())
        {
            return None;
        }

        if ctx.aria_roles().has_name_required_image_role(node) {
            let aria_label_attribute = node.find_attribute_by_name("aria-label");
            if aria_label_attribute.is_some() {
                return None;
            }

            let aria_labelledby_attribute = node.find_attribute_by_name("aria-labelledby");
            if let Some(aria_labelledby_attribute) = aria_labelledby_attribute
                && has_target(&aria_labelledby_attribute, node)
            {
                return None;
            }
            (!is_named_or_hidden_around(node)).then_some(())
        } else {
            None
        }
    }

    fn diagnostic(ctx: &RuleContext<Self>, _state: &Self::State) -> Option<RuleDiagnostic> {
        let node = ctx.query();
        let diagnostic = RuleDiagnostic::new(
                rule_category!(),
                node.syntax().text_trimmed_range(),
                markup! {
                    "Give the svg element a "<Emphasis>"title"</Emphasis>" or an "<Emphasis>"aria-label"</Emphasis>", or hide it with "<Emphasis>"aria-hidden"</Emphasis>"."
                },
            )
            .note(markup! {
                "For accessibility purposes, "<Emphasis>"SVGs"</Emphasis>" should have an alternative text, provided via "<Emphasis>"title"</Emphasis>" element. If the svg element has role=\"img\", you should add the "<Emphasis>"aria-label"</Emphasis>" or "<Emphasis>"aria-labelledby"</Emphasis>" attribute."
            });
        Some(diagnostic)
    }
}

fn has_valid_title_element(html_child_list: &HtmlElementList) -> bool {
    html_child_list.into_iter().any(|child| {
        let Some(element) = child.as_html_element() else {
            return false;
        };
        let name = child.name();
        name.is_some_and(|name| name.trim().eq_ignore_ascii_case("title"))
            && element.children().into_iter().next().is_some()
    })
}

fn is_not_shown(node: &AnyHtmlElement) -> bool {
    let Some(element) = node.as_html_element() else {
        return false;
    };
    let style = node.find_attribute_by_name("style");
    let style = style.and_then(|style| style.as_static_value());
    let is_off = style.is_some_and(|style| {
        let style = style.text().to_ascii_lowercase().replace(' ', "");
        style.contains("display:none")
    });
    let mut parts = element.children().into_iter().peekable();
    let holds_parts_only = parts.peek().is_some()
        && parts.all(|part| {
            let name = part.name();
            name.is_some_and(|name| {
                let name = name.trim();
                name.eq_ignore_ascii_case("symbol") || name.eq_ignore_ascii_case("defs")
            })
        });
    is_off || holds_parts_only || node.find_attribute_by_name("hidden").is_some()
}

fn is_named_or_hidden_around(node: &AnyHtmlElement) -> bool {
    let around = node.syntax().ancestors().skip(1);
    around
        .filter_map(HtmlElement::cast)
        .filter_map(|element| AnyHtmlElement::from(element).as_any_html_tag_element())
        .any(|element| {
            let is_control = matches!(element.tag_name_kind(), Some(T![a] | T![button]));
            get_truthy_aria_hidden_attribute(&element).is_some()
                || (is_control && has_accessible_name(&element))
        })
}

fn has_target(attribute: &AnyHtmlAttribute, node: &AnyHtmlElement) -> bool {
    let Some(names) = attribute.as_static_value() else {
        return true;
    };
    let is_inside = |id: &str| {
        let mut inside = node.syntax().descendants().filter_map(HtmlAttribute::cast);
        inside.any(|attribute| {
            let name = attribute
                .name()
                .ok()
                .and_then(|name| name.token_text_trimmed());
            name.is_some_and(|name| name.text().eq_ignore_ascii_case("id"))
                && attribute
                    .as_static_value()
                    .is_some_and(|value| value.text() == id)
        })
    };
    let mut names = names.text().split_ascii_whitespace();
    names.any(is_inside)
}
