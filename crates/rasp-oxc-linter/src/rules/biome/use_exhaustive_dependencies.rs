use oxc_macros::declare_oxc_lint;
use schemars::JsonSchema;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct UseExhaustiveDependencies(BiomeRule);

#[expect(dead_code)]
#[derive(JsonSchema)]
#[schemars(rename_all = "camelCase")]
pub struct UseExhaustiveDependenciesConfig {
    /// Hooks of the project itself, each with a `name` and, as the case may be, `closureIndex`, `dependenciesIndex` and `stableResult`.
    hooks: Vec<serde_json::Value>,
    /// Whether a dependency that the hook does not need is reported. The default is true.
    report_unnecessary_dependencies: Option<bool>,
    /// Whether a hook without a list of dependencies is reported. The default is false.
    report_missing_dependencies_array: Option<bool>,
}

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Enforce correct dependency usage within React hooks.
    ///
    /// ### Why is this bad?
    ///
    /// React components have access to various [hooks](https://react.dev/reference/react/hooks) that can perform
    /// various actions like querying and updating state.
    ///
    /// For hooks that trigger whenever a variable changes (such as `useEffect` and `useMemo`),
    /// React relies on the hook's listed dependencies array to determine when to re-compute Effects and re-render the page.
    ///
    /// This can lead to unexpected behavior when dependencies are incorrectly specified:
    /// ```jsx,ignore
    ///
    /// function ticker() {
    ///   const [count, setCount] = useState(0);
    ///
    ///   /** Increment the count once per second. */
    ///   function onTick() {
    ///     setCount(count + 1);
    ///   }
    ///
    ///   // React _thinks_ this code doesn't depend on anything else, so
    ///   // it will only use the _initial_ version of `onTick` when rendering the component.
    ///   // As a result, our normally-dynamic counter will always display 1!
    ///   // This is referred to as a "stale closure", and is a common pitfall for beginners.
    ///   useEffect(() => {
    ///     const id = setInterval(onTick, 1000);
    ///     return () => clearInterval(id);
    ///   }, []);
    ///
    ///   return <h1>Counter: {count}</h1>;
    /// }
    /// ```
    ///
    /// ```jsx,ignore
    /// function apples() {
    ///   const [count, setCount] = useState(0);
    ///   const [message, setMessage] = useState("We have 0 apples!");
    ///
    ///   // React _thinks_ this code depends on BOTH `count` and `message`, and will re-run the hook whenever
    ///   // `message` is changed despite it not actually being used inside the closure.
    ///   // In fact, this will create an infinite loop due to our hook updating `message` and triggering itself again!
    ///   useEffect(() => {
    ///     setMessage(`We have ${count} apples!`)
    ///   }, [count, message]);
    ///
    /// }
    /// ```
    ///
    /// This rule attempts to prevent such issues by diagnosing potentially incorrect or invalid usages of hook dependencies.
    ///
    /// ### Default Behavior
    /// By default, the following hooks (and their Preact counterparts) will have their arguments checked by this rule:
    ///
    /// - `useEffect`
    /// - `useLayoutEffect`
    /// - `useInsertionEffect`
    /// - `useCallback`
    /// - `useMemo`
    /// - `useImperativeHandle`
    ///
    /// #### Stable results
    /// When a hook is known to have a stable return value (one whose identity doesn't change across invocations),
    /// that value doesn't need to and _should not_ be specified as a dependency.
    /// For example, setters returned by React's `useState` hook will not change throughout the lifetime of a program
    /// and should therefore be omitted.
    ///
    /// By default, the following hooks are considered to have stable return values:
    /// - `useState` (index 1)
    /// - `useReducer` (index 1)
    /// - `useTransition` (index 1)
    /// - `useRef`
    /// - `useEffectEvent`
    ///
    /// If you want to add custom hooks to the rule's diagnostics or specify your own functions with stable results,
    /// see the [options](#options) section for more information.
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// import { useEffect } from "react";
    ///
    /// function component() {
    ///   let a = 1;
    ///   useEffect(() => {
    ///     console.log(a);
    ///   }, []);
    /// }
    /// ```
    ///
    /// ```js
    /// import { useEffect } from "react";
    ///
    /// function badComponent() {
    ///   let a = 1;
    ///   useEffect(() => {
    ///     console.log(a);
    ///   }, "not an array");
    /// }
    /// ```
    ///
    /// ```js
    /// import { useEffect } from "react";
    ///
    /// function component() {
    ///     let unused = 1;
    ///     useEffect(() => {}, [unused]);
    /// }
    /// ```
    ///
    /// ```js
    /// import { useEffect, useState } from "react";
    ///
    /// function component() {
    ///   const [name, setName] = useState();
    ///   useEffect(() => {
    ///     console.log(name);
    ///     setName("i never change and don't need to be here");
    ///   }, [name, setName]);
    /// }
    /// ```
    ///
    /// ```js
    /// import { useEffect, useState } from "react";
    ///
    /// function component() {
    ///   const name = "foo"
    ///   // name doesn't change, so specifying it is redundant
    ///   useEffect(() => {
    ///     console.log(name);
    ///   }, [name]);
    /// }
    /// ```
    ///
    /// ```js
    /// import { useEffect } from "react";
    ///
    /// function component() {
    ///   let a = 1;
    ///   const b = a + 1;
    ///   useEffect(() => {
    ///     console.log(b);
    ///   }, []);
    /// }
    /// ```
    ///
    /// ```jsx
    /// import { useCallback } from "react";
    ///
    /// function component() {
    ///   const Component = () => null;
    ///   const render = useCallback(() => <Component />, []);
    /// }
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// import { useEffect } from "react";
    ///
    /// function component() {
    ///   let a = 1;
    ///   useEffect(() => {
    ///     console.log(a);
    ///   }, [a]);
    /// }
    /// ```
    ///
    /// ```js
    /// import { useEffect } from "react";
    ///
    /// function component() {
    ///   const SECONDS_PER_DAY = 60 * 60 * 24;
    ///   useEffect(() => {
    ///     console.log(SECONDS_PER_DAY);
    ///   });
    /// }
    /// ```
    ///
    /// ```js
    /// import { useEffect, useState } from "react";
    ///
    /// function component() {
    ///   const [name, setName] = useState();
    ///   useEffect(() => {
    ///     console.log(name);
    ///     setName("");
    ///   }, [name]);
    /// }
    /// ```
    ///
    /// Hooks not imported from React are ignored by default (unless specified inside [rule options](#options))
    /// ```ts
    /// import type { EffectCallback, DependencyList } from "react";
    /// // custom useEffect function
    /// declare function useEffect(cb: EffectCallback, deps?: DependencyList): void;
    ///
    /// function component() {
    ///   let name = "John Doe";
    ///   useEffect(() => {
    ///     console.log(name);
    ///   }, []);
    /// }
    /// ```
    ///
    /// ### Ignoring a specific dependency
    ///
    /// Sometimes you may wish to ignore a diagnostic about a specific
    /// dependency without disabling *all* linting for that hook. To do so,
    /// you may specify the name of a specific dependency between parentheses,
    /// like this:
    ///
    /// ```js
    /// import { useEffect } from "react";
    ///
    /// function component() {
    ///   let a = 1;
    ///   // biome-ignore lint/correctness/useExhaustiveDependencies(a): suppress dependency a
    ///   useEffect(() => {
    ///     console.log(a);
    ///   }, []);
    /// }
    /// ```
    ///
    /// If you wish to ignore multiple dependencies, you can add multiple
    /// comments and add a reason for each:
    ///
    /// ```js
    /// import { useEffect } from "react";
    ///
    /// function component() {
    ///   let a = 1;
    ///   let b = 1;
    ///   // biome-ignore lint/correctness/useExhaustiveDependencies(a): suppress dependency a
    ///   // biome-ignore lint/correctness/useExhaustiveDependencies(b): suppress dependency b
    ///   useEffect(() => {
    ///     console.log(a, b);
    ///   }, []);
    /// }
    /// ```
    ///
    /// :::caution
    /// Mismatching code & dependencies has a **very high risk** of creating bugs in your components.
    /// By suppressing the linter, you “lie” to React about the values your Effect depends on,
    /// so prefer changing the code over suppressing the rule where possible.
    /// :::
    ///
    /// ### Options
    ///
    /// ### `hooks`
    /// Allows specifying custom hooks (from libraries or internal projects) whose dependencies
    /// should be checked and/or which are known to have stable return values.
    ///
    /// For every hook whose dependencies you want validated, you must specify the index of both the closure
    /// using the dependencies and the dependencies array to validate it against.
    ///
    /// ##### Example
    ///
    /// ```json
    /// {
    ///   "options": {
    ///     "hooks": [
    ///       { "name": "useLocation", "closureIndex": 0, "dependenciesIndex": 1 },
    ///       { "name": "useQuery", "closureIndex": 2, "dependenciesIndex": 0 }
    ///     ]
    ///   }
    /// }
    /// ```
    ///
    /// This would enable checks on the following code snippets:
    ///
    /// ```js
    /// function Foo() {
    ///   let stateVar = 1;
    ///   useLocation(() => {console.log(stateVar)}, []);
    /// }
    /// ```
    /// ```js
    /// function Foo() {
    ///   let stateVar = 1;
    ///   useQuery([stateVar], "smthng", () => {console.log(stateVar)});
    /// }
    /// ```
    ///
    /// #### Configuring stable results
    ///
    /// As previously discussed, the lint rule takes into account so-called [stable results](#stable-results)
    /// and will ensure any such variables are _not_ specified as dependencies.
    ///
    /// You can specify custom functions as returning stable results in one of four ways:
    ///
    /// 1. `"stableResult": true` -- marks the return value as stable. An example
    ///   of a React hook that would be configured like this is `useRef()`.
    /// 2. `"stableResult": [1]` -- expects the return value to be an array and
    ///    marks the given indices as stable. An example of a React
    ///    hook that would be configured like this is `useState()`.
    /// 3. `"stableResult": 1` -- shorthand for option 2 (`"stableResult": [1]`).
    ///    Useful for hooks that only have a single stable return.
    /// 4. `"stableResult": ["setValue"]` -- expects the return value to be an
    ///    object and marks the properties with the given keys as stable.
    ///
    /// ##### Example
    ///
    /// ```json
    /// {
    ///   "options": {
    ///     "hooks": [
    ///       { "name": "useDispatch", "stableResult": true }
    ///     ]
    ///   }
    /// }
    /// ```
    ///
    /// With this configuration, the following is valid:
    ///
    /// ```js
    /// const dispatch = useDispatch();
    /// // No need to list `dispatch` as dependency since it doesn't change
    /// const doAction = useCallback(() => dispatch(someAction()), []);
    /// ```
    ///
    /// ### `reportUnnecessaryDependencies`
    ///
    /// If set to `false`, the rule will not trigger diagnostics for unused dependencies passed to hooks that do not use them.
    ///
    /// :::caution
    /// Over-specifying dependencies can reduce application performance or even cause infinite loops, so caution is advised.
    /// :::
    ///
    /// Default: `true`
    ///
    /// ##### Example
    ///
    /// ```json
    /// {
    ///   "options": {
    ///     "reportUnnecessaryDependencies": false
    ///   }
    /// }
    /// ```
    ///
    /// ```jsx
    /// import { useEffect } from "react";
    ///
    /// function Foo() {
    ///   let stateVar = 1;
    ///   // not used but still OK
    ///   useEffect(() => {}, [stateVar]);
    /// }
    /// ```
    ///
    /// ### `reportMissingDependenciesArray`
    ///
    /// If enabled, the rule will also trigger diagnostics for hooks that lack dependency arrays altogether,
    /// requiring any hooks lacking dependencies to explicitly specify an empty array.
    ///
    /// Default: `false`
    ///
    /// ##### Example
    ///
    /// ```json
    /// {
    ///   "options": {
    ///     "reportMissingDependenciesArray": true
    ///   }
    /// }
    /// ```
    ///
    /// ```jsx
    /// function noArrayYesProblem() {
    ///   let stateVar = 1;
    ///   React.useEffect(() => {});
    /// }
    /// ```
    UseExhaustiveDependencies,
    biome,
    nursery,
    suggestion,
    config = UseExhaustiveDependenciesConfig,
    version = "0.2.0",
    short_description = "Enforce correct dependency usage within React hooks.",
);

impl Rule for UseExhaustiveDependencies {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("useExhaustiveDependencies", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("useExhaustiveDependencies", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
