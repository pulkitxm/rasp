use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoUselessFragments(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow unnecessary JSX fragments.
    ///
    /// ### Why is this bad?
    ///
    /// A fragment groups JSX children without adding an HTML element. An empty fragment or a
    /// fragment around a single child usually adds nesting without changing the rendered output.
    /// In Astro templates, fragments with properties are allowed, for example
    /// `<Fragment slot="name">`.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```jsx
    /// <>
    ///     <>foo</>
    ///     <SomeComponent />
    /// </>
    /// ```
    ///
    /// ```jsx
    /// <></>
    /// ```
    ///
    /// ```jsx
    /// <Component prop={<><div /></>} />
    /// ```
    ///
    /// Biome cannot safely fix an empty fragment used as an attribute value, because removing the
    /// fragment would leave the attribute without a value:
    ///
    /// ```jsx
    /// <Component prop={<>{}</>} />
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```jsx
    /// <>
    /// foo
    /// </>
    /// ```
    ///
    /// ```jsx
    /// <React.Fragment>
    /// foo
    /// </React.Fragment>
    /// ```
    ///
    /// ```jsx
    /// <>
    ///     <Foo />
    ///     <Bar />
    /// </>
    /// ```
    ///
    /// ```jsx
    /// <>foo {bar}</>
    /// ```
    NoUselessFragments,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description = "Disallow unnecessary JSX fragments.",
);

impl Rule for NoUselessFragments {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noUselessFragments", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noUselessFragments", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
