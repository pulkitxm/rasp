use biome_js_factory::make::{self, jsx_child_list};
use biome_js_syntax::{
    AnyJsStatement, AnyJsxChild, JsLanguage, JsModuleItemList, JsStatementList, JsxChildList, T,
};
use biome_rowan::{AstNode, BatchMutation};

pub trait JsBatchMutation {
    /// Remove the statement, by either
    /// - removing it from its parent if the parent is a [JsStatementList], or
    /// - removing it from the module item list, or
    /// - replacing it with an empty statement.
    fn remove_statement(&mut self, statement: AnyJsStatement);

    /// Adds a list of jsx elements replacing the given element.
    ///
    /// If you want to replace an element with it's children, use [`Self::replace_jsx_element_with_own_children`].
    ///
    /// ### Example:
    ///
    /// Before replacing the `<li>foo</li>`:
    /// ```jsx
    /// <ul>
    ///     <li>foo</li>
    ///     <li>bar</li>
    /// </ul>
    /// ```
    /// After:
    /// ```jsx
    /// <div>
    ///     <li>baz</li>
    ///     <li>qux</li>
    ///     <li>bar</li>
    /// </div>
    /// ```
    fn add_jsx_elements_replacing_element<I>(
        &mut self,
        remove_element: &AnyJsxChild,
        new_elements: I,
    ) -> bool
    where
        I: IntoIterator<Item = AnyJsxChild>;

    /// Remove a JSX element while preserving it's children.
    ///
    /// ### Example
    ///
    /// Before unwrapping the `<div>`
    /// ```jsx
    /// <div>
    ///     <span>foo</span>
    ///     <span>bar</span>
    /// </div>
    /// ```
    /// After:
    /// ```jsx
    /// <span>foo</span>
    /// <span>bar</span>
    /// ```
    fn replace_jsx_element_with_own_children(&mut self, element: &AnyJsxChild) -> bool {
        let children = match element {
            AnyJsxChild::JsxElement(element) => element.elements(),
            AnyJsxChild::JsxFragment(fragment) => fragment.elements(),
            _ => return false,
        };
        self.add_jsx_elements_replacing_element(element, children)
    }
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

    fn add_jsx_elements_replacing_element<I>(
        &mut self,
        remove_element: &AnyJsxChild,
        new_elements: I,
    ) -> bool
    where
        I: IntoIterator<Item = AnyJsxChild>,
    {
        let old_list = remove_element
            .syntax()
            .parent()
            .and_then(JsxChildList::cast);
        if let Some(old_list) = &old_list {
            let jsx_child_list = {
                let mut new_items = vec![];
                let mut old_elements = old_list.into_iter();

                #[expect(
                    clippy::while_let_on_iterator,
                    reason = "We do things with the remaining elements when the loop breaks, and this reads better than using a for loop."
                )]
                while let Some(next_element) = old_elements.next() {
                    if &next_element == remove_element {
                        // intentionally skip this element
                        break;
                    }
                    new_items.push(next_element.clone());
                }

                new_items.extend(new_elements);
                new_items.extend(old_elements);

                jsx_child_list(new_items)
            };

            self.replace_node_discard_trivia(old_list.clone(), jsx_child_list);
            true
        } else {
            false
        }
    }
}
