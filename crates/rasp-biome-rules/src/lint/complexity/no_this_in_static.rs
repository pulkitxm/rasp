use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_factory::make;
use biome_js_syntax::{
    AnyJsClass, AnyJsClassMember, AnyJsExpression, JsArrowFunctionExpression, JsIdentifierBinding,
    JsNewExpression, JsSuperExpression, JsSyntaxKind, JsSyntaxToken, JsThisExpression,
};
use biome_rowan::{AstNode, AstNodeList, BatchMutationExt, SyntaxResult, declare_node_union};
use biome_rule_options::no_this_in_static::NoThisInStaticOptions;

use crate::{
    JsRuleAction,
    services::{control_flow::AnyJsControlFlowRoot, semantic::Semantic},
};

declare_lint_rule! {
    /// Disallow `this` and `super` in `static` contexts.
    ///
    /// In JavaScript, the `this` keyword in static contexts refers to the class (the constructor) instance,
    /// not an instance of the class. This can be confusing for developers coming from other languages where
    /// `this` typically refers to an instance of the class, not the class itself.
    ///
    /// Similarly, `super` in static contexts refers to the parent class, not an instance of the class.
    /// This can lead to unexpected behavior if not properly understood.
    ///
    /// This rule enforces the use of the class name itself to access static methods,
    /// which can make the code clearer and less prone to errors. It helps to prevent
    /// misunderstandings and bugs that can arise from the unique behavior of `this` and `super` in static contexts.
    ///
    /// ## Example
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    ///  class A {
    ///     static CONSTANT = 0;
    ///
    ///     static foo() {
    ///         this.CONSTANT;
    ///     }
    ///  }
    /// ```
    ///
    /// ```js,expect_diagnostic
    ///  class B extends A {
    ///     static bar() {
    ///         super.CONSTANT;
    ///     }
    ///  }
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// class B extends A {
    ///     static ANOTHER_CONSTANT = A.CONSTANT + 1;
    ///
    ///     static foo() {
    ///         A.CONSTANT;
    ///         B.ANOTHER_CONSTANT;
    ///     }
    ///
    ///     bar() {
    ///         this.property;
    ///     }
    /// }
    /// ```
    ///
    /// ```js
    /// class A {
    ///    static foo() {
    ///        doSomething()
    ///    }
    ///
    ///    bar() {
    ///      A.foo()
    ///    }
    /// }
    /// ```
    ///
    pub NoThisInStatic {
        version: "1.3.1",
        name: "noThisInStatic",
        language: "js",
        sources: &[RuleSource::EslintMysticatea("no-this-in-static").same()],
        recommended: true,
        severity: Severity::Warning,
        fix_kind: FixKind::Unsafe,
    }
}

impl Rule for NoThisInStatic {
    type Query = Semantic<JsThisSuperExpression>;
    type State = ();
    type Signals = Option<Self::State>;
    type Options = NoThisInStaticOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let this_super_expression = ctx.query();
        if this_super_expression.is_new_this_callee() {
            return None;
        }

        static_member(this_super_expression)?;
        Some(())
    }

    fn diagnostic(ctx: &RuleContext<Self>, _: &Self::State) -> Option<RuleDiagnostic> {
        let this_super_expression = ctx.query();
        let this_super_token = this_super_expression.token().ok()?;
        let text = this_super_token.text_trimmed();
        let note = if let JsThisSuperExpression::JsSuperExpression(_) = this_super_expression {
            markup! {
                <Emphasis>"super"</Emphasis>" refers to a parent class."
            }
        } else {
            markup! {
                <Emphasis>"this"</Emphasis>" refers to the class."
            }
        };
        Some(RuleDiagnostic::new(
            rule_category!(),
            this_super_expression.range(),
            markup! {
                "Using "<Emphasis>{text}</Emphasis>" in a "<Emphasis>"static"</Emphasis>" context can be confusing."
            },
        ).note(note))
    }

    fn action(ctx: &RuleContext<Self>, _: &Self::State) -> Option<JsRuleAction> {
        let this_super_expression = ctx.query();
        if is_called_on_this(this_super_expression) {
            return None;
        }
        let member = static_member(this_super_expression)?;
        let class = member.syntax().ancestors().find_map(AnyJsClass::cast)?;
        let suggested_class_name = if let JsThisSuperExpression::JsSuperExpression(_) =
            this_super_expression
        {
            let extends_clause = class.extends_clause()?;
            let super_class_name = extends_clause.super_class().ok()?;
            let AnyJsExpression::JsIdentifierExpression(super_class_name) = super_class_name else {
                return None;
            };
            let parent = ctx.model().binding(&super_class_name.name().ok()?);
            if parent.is_some_and(|parent| parent.all_writes().next().is_some()) {
                return None;
            }
            super_class_name
        } else {
            let class_name = class.id()?.as_js_identifier_binding()?.name_token().ok()?;
            make::js_identifier_expression(make::js_reference_identifier(class_name))
        };
        let name = suggested_class_name.syntax().text_trimmed().to_string();
        let is_shadowed = member
            .syntax()
            .descendants()
            .filter_map(JsIdentifierBinding::cast)
            .any(|binding| binding.syntax().text_trimmed() == name.as_str());
        if is_shadowed {
            return None;
        }
        let expr = AnyJsExpression::cast_ref(this_super_expression.syntax())?;
        let mut mutation = ctx.root().begin();
        mutation.replace_node(expr, suggested_class_name.into());
        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { "Use the class name instead." }.to_owned(),
            mutation,
        ))
    }
}

fn static_member(expression: &JsThisSuperExpression) -> Option<AnyJsClassMember> {
    let mut is_name_of_parent = false;
    let mut is_in_a_decorator = false;
    expression
        .syntax()
        .ancestors()
        .skip(1)
        .find(|node| {
            if node.kind() == JsSyntaxKind::JS_DECORATOR {
                is_in_a_decorator = true;
            } else if AnyJsClass::can_cast(node.kind()) {
                is_in_a_decorator = false;
            }
            let is_inside = !is_name_of_parent && !is_in_a_decorator;
            is_name_of_parent = node.kind() == JsSyntaxKind::JS_COMPUTED_MEMBER_NAME;
            is_inside
                && (node.kind() == JsSyntaxKind::JS_PROPERTY_CLASS_MEMBER
                    || AnyJsControlFlowRoot::can_cast(node.kind()))
                && !JsArrowFunctionExpression::can_cast(node.kind())
        })
        .and_then(AnyJsClassMember::cast)
        .filter(|member| !declares_its_this(expression, member))
        .filter(|member| match member {
            AnyJsClassMember::JsGetterClassMember(member) => member
                .modifiers()
                .iter()
                .any(|modifier| modifier.as_js_static_modifier().is_some()),
            AnyJsClassMember::JsMethodClassMember(member) => member
                .modifiers()
                .iter()
                .any(|modifier| modifier.as_js_static_modifier().is_some()),
            AnyJsClassMember::JsSetterClassMember(member) => member
                .modifiers()
                .iter()
                .any(|modifier| modifier.as_js_static_modifier().is_some()),
            AnyJsClassMember::JsStaticInitializationBlockClassMember(_) => true,
            _ => false,
        })
}

fn declares_its_this(expression: &JsThisSuperExpression, member: &AnyJsClassMember) -> bool {
    let AnyJsClassMember::JsMethodClassMember(method) = member else {
        return false;
    };
    matches!(expression, JsThisSuperExpression::JsThisExpression(_))
        && method.parameters().is_ok_and(|parameters| {
            parameters
                .items()
                .syntax()
                .children()
                .any(|parameter| parameter.kind() == JsSyntaxKind::TS_THIS_PARAMETER)
        })
}

fn is_called_on_this(expression: &JsThisSuperExpression) -> bool {
    if !matches!(expression, JsThisSuperExpression::JsSuperExpression(_)) {
        return false;
    }
    let Some(member) = expression.syntax().parent() else {
        return true;
    };
    if matches!(
        member.kind(),
        JsSyntaxKind::JS_STATIC_MEMBER_ASSIGNMENT | JsSyntaxKind::JS_COMPUTED_MEMBER_ASSIGNMENT
    ) {
        return true;
    }
    let mut node = member;
    while let Some(parent) = node.parent() {
        match parent.kind() {
            JsSyntaxKind::JS_PARENTHESIZED_EXPRESSION => node = parent,
            JsSyntaxKind::JS_CALL_EXPRESSION | JsSyntaxKind::JS_TEMPLATE_EXPRESSION => {
                return parent.first_child().as_ref() == Some(&node);
            }
            _ => return false,
        }
    }
    false
}

declare_node_union! {
    pub JsThisSuperExpression = JsSuperExpression | JsThisExpression
}

impl JsThisSuperExpression {
    fn token(&self) -> SyntaxResult<JsSyntaxToken> {
        match self {
            Self::JsSuperExpression(expr) => expr.super_token(),
            Self::JsThisExpression(expr) => expr.this_token(),
        }
    }

    fn is_new_this_callee(&self) -> bool {
        matches!(self, Self::JsThisExpression(_))
            && self
                .syntax()
                .parent()
                .and_then(JsNewExpression::cast)
                .is_some_and(|new_expression| {
                    new_expression.callee().is_ok_and(|callee| {
                        callee.syntax() == self.syntax()
                    })
                })
    }
}
