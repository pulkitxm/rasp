use crate::JsRuleAction;
use crate::services::semantic::Semantic;
use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
    options::PreferredQuote,
};
use biome_console::markup;
use biome_diagnostics::Severity;
use biome_js_factory::make::{js_directive, js_directive_list, token};
use biome_languages::JsFileSource;
use biome_js_semantic::{BindingExtensions, SemanticModel};
use biome_js_syntax::{
    JsFunctionExpression, JsIdentifierAssignment, JsScript, JsStaticMemberExpression, JsSyntaxKind,
    JsSyntaxNode, JsSyntaxToken, T,
};
use biome_rowan::{AstNode, AstNodeList, BatchMutationExt, TriviaPieceKind};
use biome_rule_options::use_strict_mode::UseStrictModeOptions;

declare_lint_rule! {
    /// Enforce the use of the directive `"use strict"` in script files.
    ///
    /// The JavaScript [strict mode](https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Strict_mode) prohibits some obsolete JavaScript syntaxes and makes some slight semantic changes to allow more optimizations by JavaScript engines.
    /// EcmaScript modules are always in strict mode, while JavaScript scripts are by default in non-strict mode, also known as _sloppy mode_.
    /// A developer can add the `"use strict"` directive at the start of a script file to enable the strict mode in that file.
    ///
    /// Biome considers a CommonJS (`.cjs`) file as a script file.
    /// By default, Biome recognizes a JavaScript file (`.js`) as a module file, except if `"type": "commonjs"` is specified in `package.json`.
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```cjs,expect_diagnostic
    /// var a = 1;
    /// ```
    ///
    /// ### Valid
    ///
    /// ```cjs
    /// "use strict";
    ///
    /// var a = 1;
    /// ```
    ///
    pub UseStrictMode {
        version: "1.8.0",
        name: "useStrictMode",
        language: "js",
        sources: &[RuleSource::Eslint("strict").inspired()],
        recommended: false,
        severity: Severity::Warning,
        fix_kind: FixKind::Safe,
    }
}

impl Rule for UseStrictMode {
    type Query = Semantic<JsScript>;
    type State = ();
    type Signals = Option<Self::State>;
    type Options = UseStrictModeOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        if ctx
            .source_type::<JsFileSource>()
            .as_embedding_kind()
            .is_vue_event_handler()
        {
            return None;
        }

        let node = ctx.query();

        if node.directives().is_empty() && node.statements().is_empty() {
            return None;
        }

        if node.directives().iter().any(|directive| {
            directive
                .inner_string_text()
                .is_ok_and(|text| text.text() == "use strict")
        }) {
            return None;
        }

        Some(())
    }

    fn diagnostic(ctx: &RuleContext<Self>, _state: &Self::State) -> Option<RuleDiagnostic> {
        let node = ctx.query();
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                node.range(),
                markup! {
                    "Unexpected absence of the directive "<Emphasis>"\"use strict\"."</Emphasis>
                },
            )
            .note(markup! {
                "Strict mode allows to opt-in some optimisations of the runtime engines, and it eliminates some JavaScript silent errors by changing them to throw errors."
            })
            .note(markup!{
                "Check the "<Hyperlink href="https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Strict_mode">"MDN web docs"</Hyperlink>" for more information regarding strict mode."
            }),
        )
    }

    fn action(ctx: &RuleContext<Self>, _state: &Self::State) -> Option<JsRuleAction> {
        let node = ctx.query().clone();
        if needs_sloppy_mode(&node, ctx.model()) {
            return None;
        }
        let mut mutation = ctx.root().begin();
        let value = match ctx.preferred_quote() {
            PreferredQuote::Double => "\"use strict\"",
            PreferredQuote::Single => "'use strict'",
        };

        // check if the first statement has a newline as the first trivia.
        let is_statement_first_trivia_newline = node
            .statements()
            .syntax()
            .first_leading_trivia()
            .is_some_and(|f| {
                f.pieces()
                    .next()
                    .is_some_and(|piece| piece.kind() == TriviaPieceKind::Newline)
            });

        let mut leading_trivia = Vec::new();
        let mut trailing_trivia = Vec::new();

        // if the script has directives or an interpreter directive, add a newline before the "use strict" directive.
        if !node.directives().is_empty() || node.interpreter_token().is_some() {
            leading_trivia.push((TriviaPieceKind::Newline, "\n"));
        }

        // if the script has statements and the first statement does not have a newline before it, add a newline behind the "use strict" directive.
        if !node.statements().is_empty() && !is_statement_first_trivia_newline {
            trailing_trivia.push((TriviaPieceKind::Newline, "\n"));
        }

        let mut strict_directive_token =
            JsSyntaxToken::new_detached(JsSyntaxKind::JSX_STRING_LITERAL, value, [], []);

        if !leading_trivia.is_empty() {
            strict_directive_token = strict_directive_token.with_leading_trivia(leading_trivia);
        }

        let mut strict_directive = js_directive(strict_directive_token);

        if !trailing_trivia.is_empty() {
            strict_directive = strict_directive
                .with_semicolon_token(token(T![;]).with_trailing_trivia(trailing_trivia))
        } else {
            strict_directive = strict_directive.with_semicolon_token(token(T![;]));
        };

        let directives = js_directive_list(
            node.directives()
                .into_iter()
                .chain([strict_directive.build()])
                .collect::<Vec<_>>(),
        );

        let new_node = node.clone().with_directives(directives);

        // use replace_element_discard_trivia to prevent duplication of the leading comment when it is the first element in the node's leading trivia.
        mutation.replace_element_discard_trivia(node.into(), new_node.into());
        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup!("Insert a top level "<Emphasis>"\"use strict\""</Emphasis>".").to_owned(),
            mutation,
        ))
    }
}

const NAMES_OF_A_MODULE: [&str; 3] = ["exports", "module", "require"];

/// Tells whether strict mode breaks the script: a value set to a name that nothing declares,
/// `arguments.callee`, or the global object read as `this` in a function called on the spot.
fn needs_sloppy_mode(script: &JsScript, model: &SemanticModel) -> bool {
    script.syntax().descendants().any(|node| match node.kind() {
        JsSyntaxKind::JS_IDENTIFIER_ASSIGNMENT => {
            JsIdentifierAssignment::cast(node).is_some_and(|target| {
                target.binding(model).is_none()
                    && target.name_token().is_ok_and(|name| {
                        !NAMES_OF_A_MODULE.contains(&name.text_trimmed())
                    })
            })
        }
        JsSyntaxKind::JS_STATIC_MEMBER_EXPRESSION => JsStaticMemberExpression::cast(node)
            .is_some_and(|member| {
                let text = member.to_trimmed_text();
                matches!(text.text(), "arguments.callee" | "arguments.caller")
            }),
        JsSyntaxKind::JS_THIS_EXPRESSION => is_this_of_a_called_function(&node),
        _ => false,
    })
}

fn is_this_of_a_called_function(this: &JsSyntaxNode) -> bool {
    let function = this.ancestors().find(|node| {
        matches!(
            node.kind(),
            JsSyntaxKind::JS_FUNCTION_EXPRESSION
                | JsSyntaxKind::JS_FUNCTION_DECLARATION
                | JsSyntaxKind::JS_METHOD_CLASS_MEMBER
                | JsSyntaxKind::JS_METHOD_OBJECT_MEMBER
                | JsSyntaxKind::JS_GETTER_CLASS_MEMBER
                | JsSyntaxKind::JS_GETTER_OBJECT_MEMBER
                | JsSyntaxKind::JS_SETTER_CLASS_MEMBER
                | JsSyntaxKind::JS_SETTER_OBJECT_MEMBER
                | JsSyntaxKind::JS_CONSTRUCTOR_CLASS_MEMBER
                | JsSyntaxKind::JS_PROPERTY_CLASS_MEMBER
                | JsSyntaxKind::JS_STATIC_INITIALIZATION_BLOCK_CLASS_MEMBER
        )
    });
    let Some(function) = function.and_then(JsFunctionExpression::cast) else {
        return false;
    };
    let user = function
        .syntax()
        .ancestors()
        .skip(1)
        .find(|node| node.kind() != JsSyntaxKind::JS_PARENTHESIZED_EXPRESSION);
    user.is_some_and(|user| {
        user.kind() == JsSyntaxKind::JS_CALL_EXPRESSION
            && user
                .first_child()
                .is_some_and(|callee| callee.text_trimmed_range().contains_range(function.range()))
    })
}
