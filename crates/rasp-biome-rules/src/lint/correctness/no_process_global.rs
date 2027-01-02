use crate::JsRuleAction;
use crate::services::semantic::Semantic;
use crate::utils::module_kind::{KindOfFile, takes_a_default_import};
use biome_analyze::{
    FixKind, Rule, RuleDiagnostic, RuleSource, context::RuleContext, declare_lint_rule,
};
use biome_console::markup;
use biome_js_factory::make;
use biome_js_semantic::SemanticModel;
use biome_js_syntax::AnyJsRoot;
use biome_js_syntax::JsImport;
use biome_js_syntax::JsLanguage;
use biome_js_syntax::JsModuleItemList;
use biome_js_syntax::JsSyntaxKind;
use biome_js_syntax::JsUnaryExpression;
use biome_js_syntax::JsUnaryOperator;
use biome_js_syntax::T;
use biome_js_syntax::{AnyPossibleGlobalIdentifier, global_identifier};
use biome_rowan::AstNode;
use biome_rowan::BatchMutationExt;
use biome_rowan::SyntaxElement;
use biome_rowan::SyntaxNode;
use biome_rowan::TextRange;
use biome_rowan::TriviaPieceKind;
use biome_rule_options::no_process_global::NoProcessGlobalOptions;
use smallvec::SmallVec;
use smallvec::smallvec;

declare_lint_rule! {
    /// Disallow the use of `process` global.
    ///
    /// Node.js and Deno expose `process` global but they are hard to statically analyze by tools,
    /// so code should not assume they are available. Instead, `import process from "node:process"`.
    ///
    ///
    /// ## Examples
    ///
    /// ### Invalid
    ///
    /// ```js,expect_diagnostic
    /// const foo = process.env.FOO;
    /// ```
    ///
    /// ### Valid
    ///
    /// ```js
    /// import process from "node:process";
    ///
    /// const foo = process.env.FOO;
    /// ```
    ///
    /// The rule is not able to detect cases where the global object is aliased:
    ///
    /// ```js
    /// const foo = globalThis;
    /// const bar = foo.process;
    /// ```
    ///
    pub NoProcessGlobal {
        version: "2.0.0",
        name: "noProcessGlobal",
        language: "js",
        sources: &[RuleSource::DenoLint("no-process-global").same()],
        recommended: false,
        fix_kind: FixKind::Safe,
    }
}

impl Rule for NoProcessGlobal {
    type Query = Semantic<AnyPossibleGlobalIdentifier>;
    type State = ();
    type Signals = Option<Self::State>;
    type Options = NoProcessGlobalOptions;

    fn run(ctx: &RuleContext<Self>) -> Self::Signals {
        let node = ctx.query();
        let model = ctx.model();
        let (reference, name) = global_identifier(node)?;
        if name.text() != "process" {
            return None;
        }
        model.binding(&reference).is_none().then_some(())
    }

    fn diagnostic(ctx: &RuleContext<Self>, _state: &Self::State) -> Option<RuleDiagnostic> {
        let node = ctx.query();
        Some(
            RuleDiagnostic::new(
                rule_category!(),
                node.range(),
                markup! {
                    "Usage of the `process` global is discouraged."
                },
            ).note(markup! {
                "`process` global is hard for tools to statically analyze, so code should not assume they are available."
            })
        )
    }

    fn action(ctx: &RuleContext<Self>, _state: &Self::State) -> Option<JsRuleAction> {
        let root = ctx.root();
        let with_the_import = KindOfFile::first_process(ctx.get_service(), || {
            let may_import =
                takes_a_default_import(&root, ctx.file_path()) && !asks_for_process(&root);
            may_import.then(|| first_process(&root, ctx.model())).flatten()
        });
        if with_the_import != Some(ctx.query().syntax().text_trimmed_range()) {
            return None;
        }
        let top_level_statement = ctx
            .query()
            .syntax()
            .ancestors()
            .skip(1)
            .find(is_top_level_statement)?;
        // insert new import at:
        // 1. after the most recent import statement. Or, if no such import exist
        // 2. before the first statement, after any leading trivia
        let mut most_recent_import = None;
        let mut sibling_iter = top_level_statement.prev_sibling();
        while let Some(node) = sibling_iter {
            if matches!(node.kind(), JsSyntaxKind::JS_IMPORT) {
                most_recent_import = Some(node);
                break;
            }
            sibling_iter = node.prev_sibling();
        }

        let module_item_list = top_level_statement
            .parent()
            .and_then(JsModuleItemList::cast)?
            .into_syntax();
        let mut slot = 0;
        let new_items: SmallVec<[SyntaxNode<JsLanguage>; 2]>;

        if let Some(import) = most_recent_import {
            slot = import.index();
            new_items = smallvec![import, create_process_import(false).into()];
        } else {
            new_items = smallvec![
                create_process_import(true).into(),
                module_item_list
                    .first_child()?
                    .with_leading_trivia_pieces([])?,
            ];
        }

        let new_module_item_list = module_item_list.clone().splice_slots(
            slot..(slot + 1),
            new_items
                .into_iter()
                .map(|item| Some(SyntaxElement::Node(item))),
        );

        let mut mutation = ctx.root().begin();
        mutation.replace_element(module_item_list.into(), new_module_item_list.into());

        Some(JsRuleAction::new(
            ctx.metadata().action_category(ctx.category(), ctx.group()),
            ctx.metadata().applicability(),
            markup! { "Add `import process from \"node:process\";` to this file's imports." }
                .to_owned(),
            mutation,
        ))
    }
}

fn first_process(root: &AnyJsRoot, model: &SemanticModel) -> Option<TextRange> {
    root.syntax()
        .descendants()
        .filter(|node| node.kind() == JsSyntaxKind::JS_IDENTIFIER_EXPRESSION)
        .filter_map(AnyPossibleGlobalIdentifier::cast)
        .find(|node| {
            global_identifier(node).is_some_and(|(reference, name)| {
                name.text() == "process" && model.binding(&reference).is_none()
            })
        })
        .map(|node| node.syntax().text_trimmed_range())
}

fn asks_for_process(root: &AnyJsRoot) -> bool {
    root.syntax()
        .descendants()
        .filter_map(JsUnaryExpression::cast)
        .filter(|unary| unary.operator() == Ok(JsUnaryOperator::Typeof))
        .filter_map(|unary| unary.argument().ok())
        .any(|argument| argument.to_trimmed_text().text() == "process")
}

fn is_top_level_statement(node: &SyntaxNode<JsLanguage>) -> bool {
    node.parent()
        .is_some_and(|node| JsModuleItemList::can_cast(node.kind()))
}

fn create_process_import(with_trailing_new_line: bool) -> JsImport {
    let mut semicolon = make::token(T![;]);
    if with_trailing_new_line {
        semicolon = semicolon.with_trailing_trivia([(TriviaPieceKind::Newline, "\n")]);
    }

    let source = make::js_module_source(make::js_string_literal("node:process"));
    let binding = make::js_identifier_binding(make::ident("process").with_trailing_space());
    let specifier = make::js_default_import_specifier(binding.into());
    let clause = make::js_import_default_clause(
        specifier,
        make::token(T![from]).with_trailing_space(),
        source.into(),
    )
    .build();

    make::js_import(
        make::token(T![import])
            .with_trailing_space()
            .with_leading_newline(),
        clause.into(),
    )
    .with_semicolon_token(semicolon)
    .build()
}
