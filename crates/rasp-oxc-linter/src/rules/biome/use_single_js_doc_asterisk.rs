use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseSingleJsDocAsterisk(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Enforce JSDoc comment lines to start with a single asterisk, except for the first one.
    ///
    /// ### Why is this bad?
    ///
    /// This rule ensures that every line in a JSDoc block, except the opening one, starts with exactly one asterisk (`*`).
    /// Extra asterisks are unnecessary in JSDoc comments and are often introduced by mistake.
    ///
    /// Asterisks that are part of the comment content, such as bold or italic text, are still allowed.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// /**
    /// ** Description
    /// */
    /// ```
    ///
    /// ```js
    /// /**
    /// * Description
    /// * */
    /// ```
    ///
    /// ```js
    /// /** @ts-ignore **/
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// /**
    ///  * Description
    ///  * @public
    ///  */
    /// ```
    ///
    /// ```js
    /// /** @ts-ignore */
    /// ```
    ///
    /// ```js
    /// /**
    ///  * **Bold** text
    ///  */
    /// ```
    ///
    /// ```js
    /// /**
    ///  * *Italic* text
    ///  */
    /// ```
    UseSingleJsDocAsterisk,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description =
        "Enforce JSDoc comment lines to start with a single asterisk, except for the first one.",
);

impl Rule for UseSingleJsDocAsterisk {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useSingleJsDocAsterisk", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useSingleJsDocAsterisk", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
