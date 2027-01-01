use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseStaticResponseMethods(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Use static `Response` methods instead of `new Response()` constructor when possible.
    ///
    /// ### Why is this bad?
    ///
    /// `new Response(JSON.stringify({ value: 1 }))` can be simplified to [Response.json()](https://developer.mozilla.org/en-US/docs/Web/API/Response/json).
    /// `new Response(null, { status: 301, headers: { location: 'https://example.com' } })` can be simplified to [Response.redirect()](https://developer.mozilla.org/en-US/docs/Web/API/Response/redirect_static).
    ///
    /// These methods are more concise and emphasize the intent of the code better,
    /// however they are not a direct replacement when additional options such as extra headers are needed.
    ///
    /// In case of `Response.redirect()`, the `location` header must also be a full URL, because server runtimes (Node, Deno, etc.) will throw an error for relative URLs.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// new Response(JSON.stringify({ value: 1 }));
    /// ```
    ///
    /// ```js
    /// new Response(JSON.stringify({ value: 0 }), {
    ///     headers: {
    ///         'Content-Type': 'application/json',
    ///     }
    /// })
    /// ```
    ///
    /// ```js
    /// new Response(null, {
    ///    headers: {
    ///        location: 'https://example.com',
    ///    },
    ///    status: 302,
    /// })
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// // JSON.stringify() with a replacer function
    /// new Response(JSON.stringify({ value: 0 }, () => {}))
    /// ```
    ///
    /// ```js
    /// new Response(null, {
    ///    headers: {
    ///        location: 'https://example.com',
    ///        'x-foo': 'extra-header',
    ///    },
    ///    status: 302,
    /// })
    /// ```
    ///
    /// ```js
    /// new Response(null, {
    ///    headers: {
    ///        location: '/relative-url',
    ///    },
    ///    status: 302,
    /// })
    /// ```
    UseStaticResponseMethods,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description =
        "Use static `Response` methods instead of `new Response()` constructor when possible.",
);

impl Rule for UseStaticResponseMethods {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useStaticResponseMethods", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useStaticResponseMethods", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
