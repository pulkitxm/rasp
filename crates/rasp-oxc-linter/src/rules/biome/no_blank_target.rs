use oxc_macros::declare_oxc_lint;
use schemars::JsonSchema;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoBlankTarget(BiomeRule);

#[expect(dead_code)]
#[derive(JsonSchema)]
#[schemars(rename_all = "camelCase")]
pub struct NoBlankTargetConfig {
    /// How domains that may be opened with `target="_blank"` are named.
    allow_domains: Option<Vec<String>>,
    /// Whether `rel="noreferrer"` is enough. The default is true.
    allow_no_referrer: Option<bool>,
}

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow `target="_blank"` attribute without `rel="noopener"`.
    ///
    /// ### Why is this bad?
    ///
    /// When creating an anchor `a` element, there are times when its link has
    /// to be opened in a new browser tab via the `target="_blank"` attribute.
    /// This attribute has to be paired with `rel="noopener"` or you may run
    /// into security issues.
    ///
    /// See to the [`noopener` documentation](https://html.spec.whatwg.org/multipage/links.html#link-type-noopener).
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```jsx
    /// <a href='http://external.link' target='_blank'>child</a>
    /// ```
    ///
    /// ```jsx
    /// <a href='http://external.link' target='_blank' rel='nofollow'>child</a>
    /// ```
    ///
    /// ```jsx
    /// <a {...props} href='http://external.link' target='_blank' rel='nofollow'>child</a>
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```jsx
    /// <a href='http://external.link' rel='noopener' target='_blank'>child</a>
    /// ```
    ///
    /// ```jsx
    /// <a href='http://external.link' rel='noreferrer' target='_blank'>child</a>
    /// ```
    ///
    /// ```jsx
    /// // The rule accepts elements with spread props, because the required
    /// // attribute may be injected dynamically:
    /// <a href='http://external.link' target='_blank' {...props}>child</a>
    /// ```
    ///
    /// ### Options
    ///
    /// ### `allowNoReferrer`
    ///
    /// By default, `noBlankTarget` accepts both `rel="noopener"` and
    /// `rel="noreferrer"` with links that have `target="_blank"`. This is
    /// because the latter _implies_ the former, so either one is sufficient to
    /// mitigate the security risk.
    ///
    /// However, allowing `rel="noreferrer"` may still be undesirable, because
    /// it can break tracking, which may be an undesirable side-effect. As such,
    /// you can set `allowNoReferrer: false` to _only_ accept `rel="noopener"`.
    ///
    /// See to the [`noreferrer` documentation](https://html.spec.whatwg.org/multipage/links.html#link-type-noreferrer).
    ///
    /// ```json
    /// {
    ///     "options": {
    ///         "allowNoReferrer": false
    ///     }
    /// }
    /// ```
    ///
    /// ```jsx
    /// <a href='http://external.link' rel='noreferrer' target='_blank'>child</a>
    /// ```
    ///
    /// Default: `true`
    ///
    /// ### `allowDomains`
    ///
    /// The option `allowDomains` allows specific domains to use
    /// `target="_blank"` without `rel="noopener"`. In the following
    /// configuration, it's allowed to use the domains `https://example.com` and
    /// `example.org`:
    ///
    /// ```json
    /// {
    ///     "options": {
    ///         "allowDomains": ["https://example.com", "example.org"]
    ///     }
    /// }
    /// ```
    ///
    /// ```jsx
    /// <>
    ///   <a target='_blank' testme href='https://example.com'></a>
    ///   <a target='_blank' href='example.org'></a>
    /// </>
    /// ```
    ///
    /// The diagnostic is applied to all domains not in the allow list:
    ///
    /// ```json
    /// {
    ///     "options": {
    ///         "allowDomains": ["https://example.com"]
    ///     }
    /// }
    /// ```
    ///
    /// ```jsx
    /// <>
    ///   <a target='_blank' testme href='https://example.com'></a>
    ///   <a target='_blank' href='example.org'></a>
    /// </>
    /// ```
    /// Biome doesn't check if the list contains valid URLs.
    NoBlankTarget,
    biome,
    nursery,
    fix,
    config = NoBlankTargetConfig,
    version = "0.2.0",
    short_description = "Disallow `target='_blank'` attribute without `rel='noopener'`.",
);

impl Rule for NoBlankTarget {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noBlankTarget", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noBlankTarget", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
