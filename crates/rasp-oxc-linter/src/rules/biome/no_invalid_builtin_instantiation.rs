use oxc_macros::declare_oxc_lint;

use crate::{
    context::{ContextHost, LintContext},
    rule::Rule,
    utils::BiomeRule,
};

#[derive(Debug, Default, Clone)]
pub struct NoInvalidBuiltinInstantiation(BiomeRule);

declare_oxc_lint!(
    /// ### What it does
    ///
    /// Ensure that builtins are correctly instantiated.
    ///
    /// ### Why is this bad?
    ///
    /// The following builtins require `new` to be instantiate:
    ///
    /// - ArrayBuffer
    /// - BigInt64Array
    /// - BigUint64Array
    /// - DataView
    /// - FinalizationRegistry
    /// - Float32Array
    /// - Float64Array
    /// - Int16Array
    /// - Int32Array
    /// - Int8Array
    /// - Map
    /// - Promise
    /// - Proxy
    /// - Set
    /// - SharedArrayBuffer
    /// - Uint16Array
    /// - Uint32Array
    /// - Uint8Array
    /// - Uint8ClampedArray
    /// - WeakMap
    /// - WeakRef
    /// - WeakSet
    ///
    /// Conversely, the following builtins cannot be instantiated with `new`:
    ///
    /// - BigInt
    /// - Symbol
    ///
    /// ### Examples
    ///
    /// Examples of **incorrect** code for this rule:
    ///
    /// ```js
    /// const text = new BigInt(1);
    /// ```
    ///
    /// ```js
    /// const map = Map([
    ///   ['foo', 'bar']
    /// ]);
    /// ```
    ///
    /// Examples of **correct** code for this rule:
    ///
    /// ```js
    /// const text = BigInt(1);
    /// ```
    ///
    /// ```js
    /// const map = new Map([
    ///  ['foo', 'bar']
    /// ]);
    /// ```
    NoInvalidBuiltinInstantiation,
    biome,
    nursery,
    suggestion,
    version = "0.2.0",
    short_description = "Ensure that builtins are correctly instantiated.",
);

impl Rule for NoInvalidBuiltinInstantiation {
    fn from_configuration(value: serde_json::Value) -> Result<Self, serde_json::error::Error> {
        BiomeRule::read("noInvalidBuiltinInstantiation", value).map(Self)
    }

    fn run_once(&self, ctx: &LintContext) {
        self.0.run("noInvalidBuiltinInstantiation", ctx);
    }

    fn should_run(&self, ctx: &ContextHost) -> bool {
        BiomeRule::reads(ctx)
    }
}
