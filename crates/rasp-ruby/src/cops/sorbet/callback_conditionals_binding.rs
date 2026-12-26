use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &[
        "validate",
        "validates",
        "validates_with",
        "before_validation",
        "around_validation",
        "before_create",
        "before_save",
        "before_destroy",
        "before_update",
        "after_create",
        "after_save",
        "after_destroy",
        "after_update",
        "after_touch",
        "after_initialize",
        "after_find",
        "around_create",
        "around_save",
        "around_destroy",
        "around_update",
        "before_commit",
        "after_commit",
        "after_create_commit",
        "after_destroy_commit",
        "after_rollback",
        "after_save_commit",
        "after_update_commit",
        "before_action",
        "prepend_before_action",
        "append_before_action",
        "around_action",
        "prepend_around_action",
        "append_around_action",
        "after_action",
        "prepend_after_action",
        "append_after_action",
    ],
    autocorrect: true,
    make: |_| Box::new(CallbackConditionalsBinding),
    ..CopDef::new("Sorbet/CallbackConditionalsBinding")
};

crate::patterns! {
    CONDITIONAL = r"(pair (sym {:if :unless}) $(block (send nil? {:lambda :proc}) (args) ...))";
    BINDING = r"(send (const {cbase nil?} :T) :bind self _)";
}

struct CallbackConditionalsBinding;

fn unbound_block(pair: Node<'_>) -> Option<Node<'_>> {
    let block = CONDITIONAL.captures(pair)?[0].node()?;
    let is_bound = |body: Node<'_>| body.each_node().any(|node| BINDING.matches(node));
    (!block.body().is_some_and(is_bound)).then_some(block)
}

fn surrounding_module(node: Node<'_>) -> Option<String> {
    let statements = node.parent().filter(|parent| parent.is(Kind::Begin));
    statements.unwrap_or(node).parent()?.defined_module_name()
}

fn bind<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, block: Node<'a>, module: &str) {
    let (Some(body), Some(begin), Some(end)) = (block.body(), block.loc_begin(), block.loc_end())
    else {
        return;
    };
    if block.is_single_line() && block.each_node().any(Node::is_heredoc) {
        return;
    }
    let line = block.range().source_line();
    let outer = &line[..line.len() - line.trim_start_matches(' ').len()];
    let inner = format!("{outer}{}", spaces(cx.indentation_width()));
    if block.is_single_line() {
        let before = cx.range(begin.end_pos(), body.begin_pos());
        fix.replace(before, format!("\n{inner}"));
        let after = cx.range(body.end_pos(), end.begin_pos());
        fix.replace(after, format!("\n{outer}"));
    }
    fix.insert_before(body, format!("T.bind(self, {module})\n{inner}"));
}

impl<'a> Cop<'a> for CallbackConditionalsBinding {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(module) = surrounding_module(node) else {
            return;
        };
        let hashes = node
            .arguments()
            .into_iter()
            .filter(|argument| argument.is(Kind::Hash));
        for pair in hashes.flat_map(|hash| hash.child_nodes()) {
            if let Some(block) = unbound_block(pair) {
                let message = format!(
                    "Callback conditionals should be bound to the right type. Use T.bind(self, \
                     {module})"
                );
                cx.add(pair, message, |fix| bind(cx, fix, block, &module));
            }
        }
    }
}
