use biome_js_factory::make;
use biome_js_syntax::{AnyJsStatement, JsLanguage, JsModuleItemList, JsStatementList, T};
use biome_rowan::{AstNode, BatchMutation};

pub trait JsBatchMutation {
    /// Remove the statement, by either
    /// - removing it from its parent if the parent is a [JsStatementList], or
    /// - removing it from the module item list, or
    /// - replacing it with an empty statement.
    fn remove_statement(&mut self, statement: AnyJsStatement);
}

impl JsBatchMutation for BatchMutation<JsLanguage> {
    fn remove_statement(&mut self, node: AnyJsStatement) {
        let Some(parent) = node.syntax().parent() else {
            return;
        };
        if JsStatementList::can_cast(parent.kind()) || JsModuleItemList::can_cast(parent.kind()) {
            self.remove_node(node);
        } else {
            self.replace_node(node, make::js_empty_statement(make::token(T![;])).into());
        }
    }
}
