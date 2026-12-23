use super::binary_expression_wrapping::{Layout, function_literal_of_lambda_argument};
use crate::config::{Config, Defaults};
use crate::engine::{Emitter, Rule};
use crate::ext::{Crash, Flow, OrCrash};
use crate::kind::{
    ARRAY_ACCESS_EXPRESSION, BINARY_EXPRESSION, CALL_EXPRESSION, CLASS_LITERAL_EXPRESSION,
    CLOSING_QUOTE, DOT, DOT_QUALIFIED_EXPRESSION, IMPORT_DIRECTIVE, Kind, KindSet, LBRACE,
    LONG_STRING_TEMPLATE_ENTRY, PACKAGE_DIRECTIVE, POSTFIX_EXPRESSION, PREFIX_EXPRESSION, RBRACE,
    RBRACKET, REFERENCE_EXPRESSION, RPAR, SAFE_ACCESS, SAFE_ACCESS_EXPRESSION, STRING_TEMPLATE,
};
use crate::tree::{Node, Tree};

const FORCE_MULTILINE_PROPERTY: &str =
    "ktlint_chain_method_rule_force_multiline_when_chain_operator_count_greater_or_equal_than";
const DEFAULT_OPERATOR_COUNT: usize = 4;
const INVALID_OPERATOR_COUNT: usize = 0;
const CHAIN_OPERATORS: KindSet = KindSet::new(&[DOT, SAFE_ACCESS]);
const QUALIFIED_EXPRESSIONS: KindSet =
    KindSet::new(&[DOT_QUALIFIED_EXPRESSION, SAFE_ACCESS_EXPRESSION]);
const WRAPPING_EXPRESSIONS: KindSet = KindSet::new(&[
    ARRAY_ACCESS_EXPRESSION,
    CALL_EXPRESSION,
    POSTFIX_EXPRESSION,
    PREFIX_EXPRESSION,
]);
const CHAINABLE_EXPRESSIONS: KindSet = QUALIFIED_EXPRESSIONS.or(WRAPPING_EXPRESSIONS);
const GROUP_CLOSING_TOKENS: KindSet = KindSet::new(&[CLOSING_QUOTE, RBRACE, RBRACKET, RPAR]);
const IGNORED_PARENTS: &[Kind] = &[
    IMPORT_DIRECTIVE,
    PACKAGE_DIRECTIVE,
    LONG_STRING_TEMPLATE_ENTRY,
];

#[derive(Default)]
pub struct ChainMethodContinuationRule {
    layout: Layout,
    operator_count: usize,
}

struct Chain {
    root: Node,
    operators: Vec<Node>,
    newline_before_first: bool,
    newline_between: bool,
    newline_after_last: bool,
}

impl Chain {
    const fn contains_newline(&self) -> bool {
        self.newline_before_first || self.newline_between || self.newline_after_last
    }

    fn of(tree: &Tree, node: Node) -> Flow<Option<Self>> {
        let kind = tree.kind(node);
        if QUALIFIED_EXPRESSIONS.contains(kind) {
            return chain_operator(tree, node)
                .map(|operator| Self::around(tree, node, operator))
                .transpose();
        }
        if !WRAPPING_EXPRESSIONS.contains(kind) {
            return Ok(None);
        }
        let mut single = None;
        for child in tree.children(node) {
            if let Some(chain) = Self::of(tree, child)? {
                if single.is_some() {
                    return Ok(None);
                }
                single = Some(chain);
            }
        }
        Ok(single)
    }

    fn around(tree: &Tree, root: Node, operator: Node) -> Flow<Self> {
        let previous = tree.prev_code_sibling(operator).or_crash()?;
        let next = tree.next_code_sibling(operator).or_crash()?;
        let before = Self::of(tree, previous)?;
        let after = Self::of(tree, next)?;
        let newline_after_last = after.as_ref().is_some_and(Self::contains_newline)
            || tree.text_contains(next, '\n')
            || tree
                .siblings(operator)
                .any(|sibling| tree.is_white_space_with_newline(sibling));
        let mut chain = before.unwrap_or(Self {
            root,
            operators: Vec::new(),
            newline_before_first: false,
            newline_between: false,
            newline_after_last: false,
        });
        chain.newline_between |= chain.newline_after_last || follows_newline(tree, operator);
        chain.newline_after_last = newline_after_last;
        chain.root = root;
        chain.operators.push(operator);
        chain
            .operators
            .extend(after.into_iter().flat_map(|after| after.operators));
        match chain.operators.as_slice() {
            [_] => {
                chain.newline_before_first =
                    tree.text_contains(previous, '\n') || follows_newline(tree, operator);
                chain.newline_between = false;
            }
            [first, _] if !chain.newline_between => {
                chain.newline_between = follows_newline(tree, *first);
            }
            _ => {}
        }
        Ok(chain)
    }
}

fn chain_operator(tree: &Tree, qualified: Node) -> Option<Node> {
    tree.children(qualified)
        .find(|child| CHAIN_OPERATORS.contains(tree.kind(*child)))
}

fn follows_newline(tree: &Tree, operator: Node) -> bool {
    tree.siblings_before(operator)
        .any(|sibling| tree.is_white_space_with_newline(sibling))
}

fn has_chain(tree: &Tree, node: Node) -> bool {
    let kind = tree.kind(node);
    if QUALIFIED_EXPRESSIONS.contains(kind) {
        return chain_operator(tree, node).is_some();
    }
    WRAPPING_EXPRESSIONS.contains(kind)
        && tree
            .children(node)
            .filter(|child| has_chain(tree, *child))
            .count()
            == 1
}

fn outermost_expression(tree: &Tree, qualified: Node) -> Node {
    let mut root = qualified;
    while let Some(parent) = tree
        .parent(root)
        .filter(|parent| CHAINABLE_EXPRESSIONS.contains(tree.kind(*parent)))
    {
        root = parent;
    }
    root
}

fn is_java_class_reference(tree: &Tree, operator: Node) -> bool {
    tree.is_kind(tree.parent(operator), DOT_QUALIFIED_EXPRESSION)
        && tree.is_kind(tree.prev_code_sibling(operator), CLASS_LITERAL_EXPRESSION)
        && tree.next_code_sibling(operator).is_some_and(|next| {
            tree.kind(next) == REFERENCE_EXPRESSION
                && tree.leaf_text(tree.first_child_leaf_or_self(next)) == "java"
        })
}

fn is_nested_reference(tree: &Tree, operator: Node) -> bool {
    tree.parent(operator).is_some_and(|qualified| {
        tree.kind(qualified) == DOT_QUALIFIED_EXPRESSION
            && tree.is_kind(tree.last(qualified), REFERENCE_EXPRESSION)
            && tree.first(qualified).is_some_and(|first| {
                tree.kind(first) == REFERENCE_EXPRESSION
                    || tree.is_kind(tree.last(first), REFERENCE_EXPRESSION)
            })
    })
}

fn follows_multiline_group(tree: &Tree, operator: Node) -> bool {
    let Some(closing) = tree
        .prev_leaf_where(operator, |leaf| !tree.is_white_space(leaf))
        .filter(|leaf| GROUP_CLOSING_TOKENS.contains(tree.kind(*leaf)))
    else {
        return false;
    };
    tree.is_white_space_with_newline(tree.prev_leaf(closing))
        || (tree.kind(closing) == CLOSING_QUOTE
            && tree.parent(closing).is_some_and(|template| {
                tree.kind(template) == STRING_TEMPLATE
                    && tree
                        .children(template)
                        .any(|entry| tree.text(entry) == "\n")
            }))
}

fn has_comment(tree: &Tree, operator: Node) -> bool {
    tree.parent(operator).is_some_and(|parent| {
        tree.children(parent)
            .any(|child| tree.is_part_of_comment(child))
    })
}

fn join_with_previous(tree: &mut Tree, operator: Node, emitter: &mut Emitter) {
    let Some(space) = tree
        .prev_leaf(operator)
        .filter(|leaf| tree.is_white_space_with_newline(*leaf))
    else {
        return;
    };
    let message = format!("Unexpected newline before '{}'", tree.leaf_text(operator));
    if emitter.emit(tree.start(operator), message) {
        tree.remove(space);
    }
}

fn report_comments_after_operators(tree: &Tree, chain: &Chain, emitter: &mut Emitter) {
    for operator in &chain.operators {
        if let Some(comment) = tree
            .siblings(*operator)
            .find(|sibling| !tree.is_white_space(*sibling))
            .filter(|sibling| tree.is_part_of_comment(*sibling))
        {
            emitter.report(
                tree.start(comment),
                "No comment expected at this location in method chain",
            );
        }
    }
}

fn join_with_next(tree: &mut Tree, chain: &Chain, emitter: &mut Emitter) {
    for operator in &chain.operators {
        let Some(space) = tree
            .next_leaf(*operator)
            .filter(|leaf| tree.is_white_space_with_newline(*leaf))
        else {
            continue;
        };
        let message = format!("Unexpected newline after '{}'", tree.leaf_text(*operator));
        if emitter.emit(tree.start(space).saturating_sub(1), message) {
            tree.remove(space);
        }
    }
}

impl ChainMethodContinuationRule {
    fn wraps_each_operator(&self, tree: &Tree, chain: &Chain) -> bool {
        if chain.newline_between {
            return true;
        }
        if chain.newline_after_last || chain.newline_before_first {
            return false;
        }
        let on_string_template = chain
            .operators
            .first()
            .is_some_and(|first| tree.is_kind(tree.prev_code_sibling(*first), STRING_TEMPLATE));
        !on_string_template && chain.operators.len() >= self.operator_count
    }

    fn exceeds_max_line_length(&self, tree: &Tree, chain: &Chain) -> Flow<bool> {
        if tree.is_kind(tree.parent(chain.root), BINARY_EXPRESSION) {
            return Ok(false);
        }
        let last = *chain.operators.last().or_crash()?;
        let stop = tree
            .next_code_sibling(last)
            .filter(|next| tree.kind(*next) == CALL_EXPRESSION)
            .and_then(|call| function_literal_of_lambda_argument(tree, call))
            .and_then(|literal| tree.find_child(literal, LBRACE))
            .or_else(|| tree.next_leaf(tree.last_child_leaf_or_self(chain.root)));
        self.layout.exceeds_until(tree, chain.root, stop)
    }

    fn wrap_before_operators(&self, tree: &mut Tree, chain: &Chain, emitter: &mut Emitter) -> Flow {
        let wraps =
            self.wraps_each_operator(tree, chain) || self.exceeds_max_line_length(tree, chain)?;
        let operators: Vec<Node> = chain
            .operators
            .iter()
            .copied()
            .filter(|operator| {
                !is_java_class_reference(tree, *operator) && !is_nested_reference(tree, *operator)
            })
            .collect();
        for operator in operators {
            if follows_multiline_group(tree, operator) {
                join_with_previous(tree, operator, emitter);
            } else if wraps || has_comment(tree, operator) {
                self.wrap_before(tree, operator, emitter)?;
            }
        }
        Ok(())
    }

    fn wrap_before(&self, tree: &mut Tree, operator: Node, emitter: &mut Emitter) -> Flow {
        if tree.is_white_space_with_newline(tree.prev_leaf(operator)) {
            return Ok(());
        }
        let message = format!("Expected newline before '{}'", tree.leaf_text(operator));
        if emitter.emit(tree.start(operator), message) {
            let indent = self.layout.sibling_indent(tree, operator)?;
            tree.upsert_white_space_before(operator, &indent);
        }
        Ok(())
    }
}

impl Rule for ChainMethodContinuationRule {
    fn kinds(&self) -> KindSet {
        CHAIN_OPERATORS
    }

    fn before_first_node(&mut self, config: &Config) {
        self.layout = Layout::new(config);
        self.operator_count = if config.has(FORCE_MULTILINE_PROPERTY)
            && config.property(FORCE_MULTILINE_PROPERTY).is_none()
        {
            usize::MAX
        } else {
            config.positive_int(
                FORCE_MULTILINE_PROPERTY,
                &Defaults {
                    invalid: INVALID_OPERATOR_COUNT,
                    ..Defaults::all(DEFAULT_OPERATOR_COUNT)
                },
            )
        };
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if self.operator_count == INVALID_OPERATOR_COUNT {
            return Err(Crash);
        }
        if !CHAIN_OPERATORS.contains(tree.kind(node)) || self.layout.disabled {
            return Ok(());
        }
        let Some(qualified) = tree
            .parent(node)
            .filter(|parent| QUALIFIED_EXPRESSIONS.contains(tree.kind(*parent)))
        else {
            return Ok(());
        };
        if tree
            .prev_code_sibling(node)
            .is_some_and(|previous| has_chain(tree, previous))
        {
            return Ok(());
        }
        let chain = Chain::of(tree, outermost_expression(tree, qualified))?.or_crash()?;
        if chain.operators.first() != Some(&node)
            || tree.is_any_kind(tree.parent(chain.root), IGNORED_PARENTS)
        {
            return Ok(());
        }
        self.wrap_before_operators(tree, &chain, emitter)?;
        report_comments_after_operators(tree, &chain, emitter);
        join_with_next(tree, &chain, emitter);
        Ok(())
    }
}
