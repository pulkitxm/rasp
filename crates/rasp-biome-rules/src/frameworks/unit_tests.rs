use biome_js_semantic::SemanticModel;
use biome_js_syntax::{
    AnyJsExpression, AnyJsFunctionBody, AnyJsName, JsCallExpression, JsFunctionDeclaration,
    JsIdentifierExpression, JsReferenceIdentifier, JsStatementList, JsSyntaxToken,
    JsVariableDeclarator,
};
use biome_rowan::AstNode;

/// The lifecycle hooks recognised by Jest/Vitest/similar frameworks.
///
/// Variants are ordered by execution order (earliest first), so the derived
/// `Ord` impl can be used directly to check whether hooks appear in the
/// correct sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LifecycleHook {
    BeforeAll,
    /// from `node:test`, runs before all tests in a suite.
    Before,
    BeforeEach,
    AfterEach,
    AfterAll,
    /// from `node:test`, runs after all tests in a suite.
    After,
}

impl LifecycleHook {
    /// Returns the canonical source-level name, e.g. `"beforeEach"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BeforeAll => "beforeAll",
            Self::BeforeEach => "beforeEach",
            Self::AfterEach => "afterEach",
            Self::AfterAll => "afterAll",
            Self::Before => "before",
            Self::After => "after",
        }
    }

    /// Extracts the `LifecycleHook` from a call expression's callee, returning
    /// `None` if the call is not a recognised hook (bare or member form).
    ///
    /// Bare form: `beforeEach(...)`, `afterAll(...)`, etc.
    /// Member form: `test.beforeEach(...)`, `describe.afterAll(...)`, `suite.beforeEach(...)`, etc.,
    /// where the object must be a known test root (`test`, `it`, `describe`, `suite`).
    pub fn from_call_expression(call: &JsCallExpression) -> Option<Self> {
        let callee = call.callee().ok()?.omit_parentheses();

        match callee {
            // beforeEach(...) / afterAll(...) etc.
            AnyJsExpression::JsIdentifierExpression(ident) => {
                let token = ident.name().ok()?.value_token().ok()?;
                Self::from_name(token.text_trimmed())
            }

            // test.beforeEach(...) / describe.afterAll(...) etc.
            AnyJsExpression::JsStaticMemberExpression(member) => {
                // The right-hand member must be a known hook name.
                let AnyJsName::JsName(n) = member.member().ok()? else {
                    return None;
                };
                let hook = Self::from_name(n.value_token().ok()?.text_trimmed())?;

                if matches!(hook, Self::Before | Self::After) {
                    return None;
                }

                // The left-hand object must be a known test root identifier.
                let object_is_test_root = member
                    .object()
                    .ok()
                    .map(|o| o.omit_parentheses())
                    .and_then(|o| {
                        if let AnyJsExpression::JsIdentifierExpression(i) = o {
                            Some(i)
                        } else {
                            None
                        }
                    })
                    .and_then(|i| i.name().and_then(|r| r.value_token()).ok())
                    .is_some_and(|tok| {
                        matches!(tok.text_trimmed(), "test" | "it" | "describe" | "suite")
                    });

                object_is_test_root.then_some(hook)
            }

            _ => None,
        }
    }

    fn from_name(s: &str) -> Option<Self> {
        match s {
            "beforeAll" => Some(Self::BeforeAll),
            "beforeEach" => Some(Self::BeforeEach),
            "afterEach" => Some(Self::AfterEach),
            "afterAll" => Some(Self::AfterAll),
            "before" => Some(Self::Before),
            "after" => Some(Self::After),
            _ => None,
        }
    }
}

/// Returns `true` if the call expression is a test case call:
/// `it(...)`, `test(...)`, and their variants with modifiers
/// (`.only`, `.skip`, `.each`, `.todo`, `.failing`, etc.).
/// Also covers aliases: `xit`, `xtest`, `fit`, `ftest`.
///
/// Describe blocks are excluded, only leaf test cases are matched.
pub fn is_unit_test(call: &JsCallExpression) -> bool {
    let Ok(callee) = call.callee() else {
        return false;
    };
    if !callee.contains_a_test_pattern() {
        return false;
    }
    // Exclude describe blocks, we want only leaf test cases
    !is_describe_call(call)
}

/// Returns `true` if the call expression is a describe block:
/// - Bare call: `describe(...)`, `fdescribe(...)`, `xdescribe(...)`, `suite(...)`, `fsuite(...)`, `xsuite(...)`
/// - Member call: `test.describe(...)`, `it.describe(...)`, `test.suite(...)`, `describe.each(...)`, `suite.each(...)`
///   where the object is a known test root (`test`, `it`, `describe`, or `suite`), or a modifier chain (`suite.only(...)`, `suite.skip(...)`, etc.).
///
/// Only `JsStaticMemberExpression` callees are considered, computed member
/// expressions like `obj["describe"]()` are not matched.
fn is_describe_callee(callee: &AnyJsExpression) -> bool {
    match callee {
        // describe(...) / fdescribe(...) / xdescribe(...) / suite(...) / fsuite(...) / xsuite(...)
        AnyJsExpression::JsIdentifierExpression(ident) => {
            ident.name().and_then(|r| r.value_token()).is_ok_and(|tok| {
                matches!(
                    tok.text_trimmed(),
                    "describe" | "fdescribe" | "xdescribe" | "suite" | "fsuite" | "xsuite"
                )
            })
        }

        // test.describe(...) / it.describe(...) / test.suite(...) / describe.skip(...) / suite.only(...) etc.
        AnyJsExpression::JsStaticMemberExpression(member) => {
            let member_name = member
                .member()
                .ok()
                .and_then(|m| {
                    if let AnyJsName::JsName(n) = m {
                        Some(n)
                    } else {
                        None
                    }
                })
                .and_then(|n| n.value_token().ok());

            let Some(member_name) = member_name else {
                return false;
            };

            let Ok(object) = member.object() else {
                return false;
            };
            let object = object.omit_parentheses();

            if matches!(member_name.text_trimmed(), "describe" | "suite") {
                if let AnyJsExpression::JsIdentifierExpression(i) = object {
                    return i.name().and_then(|r| r.value_token()).is_ok_and(|tok| {
                        matches!(tok.text_trimmed(), "test" | "it" | "describe" | "suite")
                    });
                }
            } else if matches!(
                member_name.text_trimmed(),
                "only" | "skip" | "fixme" | "concurrent" | "sequential"
            ) {
                return is_describe_callee(&object);
            }

            false
        }

        _ => false,
    }
}

/// Returns `true` if the call expression is a describe block:
/// - Bare call: `describe(...)`, `fdescribe(...)`, `xdescribe(...)`
/// - Member call: `test.describe(...)`, `it.describe(...)`
///   where the object is a known test root (`test`, `it`, or `describe`).
///
/// Only `JsStaticMemberExpression` callees are considered, computed member
/// expressions like `obj["describe"]()` are not matched.
pub fn is_describe_call(call: &JsCallExpression) -> bool {
    let Ok(callee) = call.callee() else {
        return false;
    };
    is_describe_callee(&callee.omit_parentheses())
}

/// Returns the statement list of a `describe` callback when the call has a
/// recognisable function or arrow-function callback.
pub fn describe_body(call: &JsCallExpression) -> Option<JsStatementList> {
    if !is_describe_call(call) {
        return None;
    }

    let args = call.arguments().ok()?;
    let [_, callback_arg] = args.get_arguments_by_index([0, 1]);
    let callback_arg = callback_arg?;
    let expr = callback_arg.as_any_js_expression()?;

    let body = match expr {
        AnyJsExpression::JsArrowFunctionExpression(arrow) => arrow.body().ok()?,
        AnyJsExpression::JsFunctionExpression(func) => {
            AnyJsFunctionBody::JsFunctionBody(func.body().ok()?)
        }
        _ => return None,
    };

    let AnyJsFunctionBody::JsFunctionBody(block) = body else {
        return None;
    };

    Some(block.statements())
}
/// The kind of test block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestBlockKind {
    Test,
    Describe,
}

impl TestBlockKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Test => "test",
            Self::Describe => "describe",
        }
    }

    /// Identifies the `TestBlockKind` of a call expression (`test`, `describe`, or `.each` variants).
    pub fn from_call_expression(call: &JsCallExpression) -> Option<Self> {
        if is_describe_call(call) {
            Some(Self::Describe)
        } else if is_unit_test(call) {
            Some(Self::Test)
        } else {
            is_each_call(call)
        }
    }
}

/// Returns the test block kind if the call is an `.each(...)` call.
pub fn is_each_call(call: &JsCallExpression) -> Option<TestBlockKind> {
    let callee = call.callee().ok()?.omit_parentheses();
    let AnyJsExpression::JsCallExpression(inner_call) = callee else {
        return None;
    };
    let inner_callee = inner_call.callee().ok()?.omit_parentheses();

    if !inner_callee.contains_a_test_each_pattern() {
        return None;
    }

    let AnyJsExpression::JsStaticMemberExpression(member) = &inner_callee else {
        return None;
    };
    let object = member.object().ok()?.omit_parentheses();

    if is_describe_callee(&object) {
        Some(TestBlockKind::Describe)
    } else {
        Some(TestBlockKind::Test)
    }
}

pub(crate) fn calls_an_own_function(callee: &AnyJsExpression, model: &SemanticModel) -> bool {
    let AnyJsExpression::JsIdentifierExpression(identifier) = callee.clone().omit_parentheses()
    else {
        return false;
    };
    is_own_function(&identifier, model).unwrap_or(false)
}

fn is_own_function(identifier: &JsIdentifierExpression, model: &SemanticModel) -> Option<bool> {
    let declaration = model.binding(&identifier.name().ok()?)?.syntax().parent()?;
    if JsFunctionDeclaration::can_cast(declaration.kind()) {
        return Some(true);
    }
    let value = JsVariableDeclarator::cast(declaration)?
        .initializer()?
        .expression()
        .ok()?
        .omit_parentheses();
    Some(matches!(
        value,
        AnyJsExpression::JsArrowFunctionExpression(_) | AnyJsExpression::JsFunctionExpression(_)
    ))
}

pub(crate) fn can_be_called(name: &str, instead_of: &JsSyntaxToken, model: &SemanticModel) -> bool {
    let Some(identifier) = instead_of.parent().and_then(JsReferenceIdentifier::cast) else {
        return true;
    };
    let replacement = model
        .scope(identifier.syntax())
        .ancestors()
        .find_map(|scope| scope.get_binding(name));
    match model.binding(&identifier) {
        Some(_) => replacement.is_some(),
        None => replacement.is_none_or(|binding| binding.is_imported()),
    }
}
