use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoBannedTypes(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Disallow primitive type aliases and misleading types.
    ///
    /// ### Why is this bad?
    ///
    /// This rule aims to prevent usage of potentially "misleading" types and type aliases
    /// which may behave unexpectedly.
    ///
    /// ### Disallow "boxed object" types like `Boolean` and `Number`
    ///
    /// JavaScript's 8 data types are described in TypeScript by the lowercase types
    /// `undefined`, `null`, `boolean`, `number`, `string`, `bigint`, `symbol`, and `object`.
    ///
    /// The latter 6 also have uppercase variants, which instead represent _interfaces_ with the shared properties of their primitive counterparts.
    /// Due to the nature of structural typing, these uppercase types accept both primitive values and non-primitive "boxed object"s
    /// like `new Boolean(true)`, despite the two behaving differently in many circumstances like equality and truthiness.
    ///
    /// It is thus considered best practice to avoid these "boxed types" in favor of their lowercase
    /// primitive counterparts.
    ///
    /// ### Disallow the unsafe `Function` type
    ///
    /// TypeScript's built-in `Function` type is capable of accepting callbacks of any shape or form,
    /// behaving equivalent to `(...rest: any[]) => any` (which uses the unsafe `any` type) when called directly. \
    /// It also accepts classes or plain objects that happen to possess all properties of the `Function` class,
    /// which is likewise a potential source of confusion.
    ///
    /// As such, it is almost always preferable to explicitly specify function parameters and return types where possible. \
    /// When a generic "catch-all" callback type is required, one of the following can be used instead:
    /// - `() => void`: A function that accepts no parameters and whose return value is ignored
    /// - `(...args: never) => unknown`: A "top type" for functions that can be _assigned_ any function type,
    ///    but can't be called directly
    ///
    /// ### Disallow the misleading empty object type `{}`
    /// `{}`, also known as the "empty object" type, _doesn't_ actually represent an empty object (despite what many new to TypeScript may assume). \
    /// Due to TypeScript's type system being _structural_ instead of nominal, it actually accepts _any non-nullish value_,
    /// The following example is thus perfectly valid TypeScript:
    ///
    /// ```ts,ignore
    /// const n: {} = 0;
    /// ```
    ///
    /// Often, developers writing `{}` actually mean one of the following:
    /// - `object`: Represents any object value
    /// - `unknown`: Represents any value at all, including `null` and `undefined`
    /// - `{ [k: keyof any]: never }` or `Record<keyof any, never>`: Represent object types whose properties are all of type `never` (and cannot be used)
    /// - `{ [myUniqueInternalSymbol]?: never }`: Represents an object type whose only "property" is an unexported `unique symbol`, thereby forcing external consumers to omit it[^2]. \
    ///   This can be used as a type guard for use in `extends` clauses or a type annotation for use in [excess property checks](https://www.typescriptlang.org/docs/handbook/2/objects.html#excess-property-checks),
    ///   both with their own respective use cases and pitfalls.
    ///
    /// To avoid confusion, this rule forbids the use of the type `{}`, except in two situations:
    ///
    /// 1. In type constraints to restrict a generic type to non-nullable types:
    ///
    /// ```ts
    /// function f<T extends {}>(x: T) {
    ///     assert(x != null);
    /// }
    /// ```
    ///
    /// 2. In a type intersection to narrow a type to its non-nullable equivalent type:
    ///
    /// ```ts
    /// type NonNullableMyType = MyType & {};
    /// ```
    ///
    /// In this last case, you can also use the `NonNullable` utility type to the same effect:
    ///
    /// ```ts
    /// // equivalent to `{}`
    /// type AnythingNotNullish = NonNullable<unknown>;
    /// ```
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```ts
    /// let foo: String = "bar";
    /// ```
    ///
    /// ```ts
    /// const bool = true as Boolean;
    /// ```
    ///
    /// ```ts
    /// let invalidTuple: [string, Number] = ["foo", 12];
    /// ```
    ///
    /// ```ts
    /// function badFunction(cb: Function) {
    ///   cb(12);
    /// }
    /// ```
    ///
    /// ```ts
    /// const notEmpty: {} = {prop: 12};
    /// ```
    ///
    /// ```ts
    /// const alsoNotAnObj: Object = "foo";
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```ts
    /// const foo: string = "bar";
    /// ```
    ///
    /// ```ts
    /// let tuple: [boolean, string] = [false, "foo"];
    /// ```
    ///
    /// ```ts
    /// function betterFunction(cb: (n: number) => string) {
    ///   return cb(12);
    /// }
    /// ```
    ///
    /// ```ts
    /// type wrapFn<T extends (...args: never) => unknown> = { func: T }
    /// ```
    ///
    /// ```ts
    /// const goodObj: object = {foo: 12};
    /// ```
    ///
    /// ```ts
    /// type emptyObj = Record<string, never>;
    /// ```
    ///
    /// Exceptions for `{}`:
    /// ```ts
    /// declare function foo<T extends {}>(x: T): void;
    /// ```
    ///
    /// ```ts
    /// type notNull<T> = T & {};
    /// ```
    ///
    /// [^1]: This is the exact same mechanism that allows passing `{ foo: number, bar: string }`
    /// to a function expecting `{ bar: string }`.
    /// Specifying `{}` doesn't restrict compatible types to ones with _exactly_ 0 properties;
    /// it simply requires they have _at least_ 0 properties.
    /// [^2]: In this case, you'd write `declare const myUniqueInternalSymbol: unique symbol` somewhere in the same file.
    NoBannedTypes,
    biome,
    nursery,
    fix,
    version = "0.2.0",
    short_description = "Disallow primitive type aliases and misleading types.",
);

impl Rule for NoBannedTypes {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noBannedTypes", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noBannedTypes", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
