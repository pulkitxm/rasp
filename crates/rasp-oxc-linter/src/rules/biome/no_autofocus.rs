use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoAutofocus(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Enforce that autoFocus prop is not used on elements.
    ///
    /// ### Why is this bad?
    ///
    /// Autofocusing elements can cause usability issues for sighted and non-sighted users, alike.
    /// But the autofocus attribute should be added to the element the user is expected to
    /// interact with immediately upon opening a modal dialog or popover.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```jsx
    /// <input autoFocus />
    /// ```
    ///
    /// ```jsx
    /// <input autoFocus="true" />
    /// ```
    ///
    /// ```jsx
    /// <input autoFocus={"false"} />
    /// ```
    ///
    /// ```jsx
    /// <input autoFocus={undefined} />
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```jsx
    /// <input />
    /// ```
    ///
    /// ```jsx
    /// <div />
    /// ```
    ///
    /// ```jsx
    /// <button />
    /// ```
    ///
    /// ```jsx
    /// // `autoFocus` prop in user created component is valid
    /// <MyComponent autoFocus={true} />
    /// ```
    ///
    /// ```jsx
    /// // `autoFocus` prop in element has `popover` attribute is valid
    /// <div popover><input autoFocus /></div>
    /// ```
    ///
    /// ```jsx
    /// // `autoFocus` prop in `dialog` is valid
    /// <dialog><input autoFocus /></dialog>
    /// ```
    ///
    /// ### Resources
    ///
    /// - [WHATWG HTML Standard, The autofocus attribute](https://html.spec.whatwg.org/multipage/interaction.html#attr-fe-autofocus)
    /// - [The accessibility of HTML 5 autofocus](https://brucelawson.co.uk/2009/the-accessibility-of-html-5-autofocus/)
    /// - [MDN Web Docs, HTMLElement: autofocus property](https://developer.mozilla.org/en-US/docs/Web/API/HTMLElement/autofocus)
    NoAutofocus,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description = "Enforce that autoFocus prop is not used on elements.",
);

impl Rule for NoAutofocus {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noAutofocus", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noAutofocus", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
