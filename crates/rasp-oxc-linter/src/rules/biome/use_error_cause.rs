use oxc_macros::declare_oxc_lint;
use schemars::JsonSchema;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseErrorCause(BiomeRule);

#[expect(dead_code)]
#[derive(JsonSchema)]
#[schemars(rename_all = "camelCase")]
pub struct UseErrorCauseConfig {
    /// Whether a `catch` without a parameter is reported as well. The default is true.
    require_catch_parameter: Option<bool>,
}

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Enforce that `new Error()` is thrown with the original error as `cause`.
    ///
    /// ### Why is this bad?
    ///
    /// When catching and rethrowing an error, it's recommended to wrap the original error in a new `Error` object to preserve the original error's stack trace and context. The original error should be passed as the `cause` property of the new `Error` object.
    ///
    /// This rule enforces that practice, helping to maintain a clear and traceable error propagation chain, which is crucial for effective debugging.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// try {
    ///   // ...
    /// } catch (err) {
    ///   throw new Error(err.message);
    /// }
    /// ```
    ///
    /// ```js
    /// try {
    ///     doSomething();
    /// } catch {
    ///     throw new Error("Something went wrong");
    /// }
    /// ```
    ///
    /// ```js
    /// try {
    ///   // ...
    /// } catch ({ message }) {
    ///   throw new Error(message);
    /// }
    /// ```
    ///
    /// Cause error is being shadowed by a closer scoped redeclaration.
    /// ```js
    /// try {
    ///     doSomething();
    /// } catch (error) {
    ///     if (whatever) {
    ///         const error = anotherError; // This declaration shadows the caught error.
    ///         throw new Error("Something went wrong", { cause: error });
    ///     }
    /// }
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// try {
    ///   // ...
    /// } catch (err) {
    ///   throw new Error("Something went wrong", { cause: err });
    /// }
    ///
    /// try {
    ///     throw "Not a rethrow, so it's ignored when nested";
    /// } catch (err) {
    ///     const fn = () => {
    ///         throw new Error("New unrelated error");
    ///     }
    ///     fn();
    /// }
    /// ```
    ///
    /// ### Options
    ///
    /// The following options are available:
    ///
    /// ### `requireCatchParameter`
    ///
    /// If `true`, the rule will report a diagnostic for a `throw` statement inside an empty `catch {}` block, recommending that the error be caught in a parameter.
    ///
    /// Default: `true`
    ///
    /// ```json
    /// {
    ///     "options": {
    ///         "requireCatchParameter": false
    ///     }
    /// }
    /// ```
    ///
    /// This option is enabled by default, meaning the following code is considered invalid:
    ///
    /// ```js
    /// try {
    ///     doSomething();
    /// } catch {
    ///     throw new Error("Something went wrong");
    /// }
    /// ```
    ///
    /// To disable this check, you would set the option to `false`:
    ///
    /// ```js
    /// try {
    ///     doSomething();
    /// } catch {
    ///     throw new Error("Something went wrong");
    /// }
    /// ```
    UseErrorCause,
    biome,
    nursery,
    config = UseErrorCauseConfig,
    version = "0.2.0",
    short_description = "Enforce that `new Error()` is thrown with the original error as `cause`.",
);

impl Rule for UseErrorCause {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useErrorCause", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useErrorCause", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
