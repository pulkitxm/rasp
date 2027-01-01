use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoComponentHookFactories(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallows defining React components or custom hooks inside other functions.
    ///
    /// ### Why is this bad?
    ///
    /// Defining components or hooks inside other functions creates new instances on every call.
    /// React treats each new instance as a completely different component, which destroys and
    /// recreates the entire component subtree on each render and causes all state to be lost.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// A component is defined inside a factory function:
    ///
    /// ```jsx
    /// function makeComponent(label) {
    ///   function MyComponent() {
    ///     return <div>{label}</div>;
    ///   }
    ///   return MyComponent;
    /// }
    /// ```
    ///
    /// A hook is defined inside a factory function:
    ///
    /// ```jsx
    /// function makeHook(key) {
    ///   function useMyHook() {
    ///     return useState(key);
    ///   }
    ///   return useMyHook;
    /// }
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// Components and hooks defined at the module level:
    ///
    /// ```jsx
    /// function MyComponent() {
    ///   return <div>Hello</div>;
    /// }
    ///
    /// function useMyHook() {
    ///   return useState(0);
    /// }
    /// ```
    ///
    /// Higher-order components that receive a component as a parameter are allowed:
    ///
    /// ```jsx
    /// function withAuth(WrappedComponent) {
    ///   function AuthenticatedComponent(props) {
    ///     return <WrappedComponent {...props} />;
    ///   }
    ///   return AuthenticatedComponent;
    /// }
    /// ```
    NoComponentHookFactories,
    biome,
    nursery,
    version = "0.2.0",
    short_description =
        "Disallows defining React components or custom hooks inside other functions.",
);

impl Rule for NoComponentHookFactories {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noComponentHookFactories", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noComponentHookFactories", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
