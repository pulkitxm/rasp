use oxc_formatter_core::{FormatContext, Placeholder, SourceText};

use crate::{
    comments::{Comments, CssComment},
    format::CssEmbeddedIn,
    options::CssFormatOptions,
    print::value_tree::AtRuleScope,
};

/// Formatting context for CSS/SCSS/Less.
pub struct CssFormatContext<'a> {
    options: CssFormatOptions,
    source_text: SourceText<'a>,
    comments: Comments<'a>,
    /// Inside a Less detached ruleset (`@var: { ... }`): property names keep
    /// their case (Prettier checks `parentNode.variable`).
    in_less_detached: std::cell::Cell<bool>,
    /// Inside an ICSS rule (`:import(...)` / `:export`): property names keep
    /// their case (Prettier's `insideIcssRuleNode`).
    in_icss_rule: std::cell::Cell<bool>,
    in_at_rule: std::cell::Cell<bool>,
    at_rule_scope: std::cell::Cell<AtRuleScope>,
    block_depth: std::cell::Cell<u32>,
    is_fragment: bool,
    counts_whole_texts: bool,
    /// What the part is embedded in (embedded entry point only);
    /// css-in-js gates the printer's placeholder handling.
    embedded_in: Option<CssEmbeddedIn>,
}

impl<'a> CssFormatContext<'a> {
    pub fn new(
        options: CssFormatOptions,
        source_code: &'a str,
        comments: &'a [CssComment],
        embedded_in: Option<CssEmbeddedIn>,
    ) -> Self {
        Self {
            options,
            source_text: SourceText::new(source_code),
            comments: Comments::new(comments),
            in_less_detached: std::cell::Cell::new(false),
            in_icss_rule: std::cell::Cell::new(false),
            in_at_rule: std::cell::Cell::new(false),
            at_rule_scope: std::cell::Cell::new(AtRuleScope::None),
            block_depth: std::cell::Cell::new(0),
            is_fragment: false,
            counts_whole_texts: true,
            embedded_in,
        }
    }

    /// The host's marker for each css-in-js `${}`, when the source may contain them.
    pub fn template_placeholder(&self) -> Option<Placeholder<'static>> {
        match self.embedded_in {
            Some(CssEmbeddedIn::CssInJsTemplate(placeholder)) => Some(placeholder),
            _ => None,
        }
    }

    /// The source is an HTML `style` attribute's value.
    pub fn is_style_attribute(&self) -> bool {
        self.embedded_in == Some(CssEmbeddedIn::HtmlStyleAttribute)
    }

    pub fn in_less_detached(&self) -> &std::cell::Cell<bool> {
        &self.in_less_detached
    }

    pub fn in_icss_rule(&self) -> &std::cell::Cell<bool> {
        &self.in_icss_rule
    }

    pub fn in_at_rule(&self) -> &std::cell::Cell<bool> {
        &self.in_at_rule
    }

    pub fn at_rule_scope(&self) -> &std::cell::Cell<AtRuleScope> {
        &self.at_rule_scope
    }

    pub fn is_in_control_directive(&self) -> bool {
        self.at_rule_scope.get() == AtRuleScope::Control
    }

    pub fn block_depth(&self) -> &std::cell::Cell<u32> {
        &self.block_depth
    }

    #[must_use]
    pub fn into_fragment(self, counts_whole_texts: bool) -> Self {
        Self { is_fragment: true, counts_whole_texts, ..self }
    }

    pub fn counts_whole_texts(&self) -> bool {
        self.counts_whole_texts
    }

    pub fn is_fragment(&self) -> bool {
        self.is_fragment
    }

    /// Returns the source text with the arena lifetime (vs the trait's borrow-elided `&str`).
    pub fn source_text(&self) -> SourceText<'a> {
        self.source_text
    }

    /// Returns the comment cursor.
    pub fn comments(&self) -> &Comments<'a> {
        &self.comments
    }
}

impl FormatContext for CssFormatContext<'_> {
    type Options = CssFormatOptions;

    fn options(&self) -> &Self::Options {
        &self.options
    }

    fn source_code(&self) -> &str {
        &self.source_text
    }
}
