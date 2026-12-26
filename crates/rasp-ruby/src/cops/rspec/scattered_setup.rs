use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::has_heredoc;
use crate::cops::rspec::final_end::final_end;
use crate::cops::rspec::hook::{hook_metadata, hook_scope, is_in_class_method, is_scope_knowable};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::place::has_own_lines;
use crate::cops::rspec::repeated::{line_list, other_lines, repeated_groups};
use crate::cops::rspec::scope::find_in_scope;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(ScatteredSetup),
    ..CopDef::new("RSpec/ScatteredSetup")
};

struct ScatteredSetup;

fn lines_text(lines: &[usize]) -> String {
    let word = if lines.len() == 1 { "line" } else { "lines" };
    format!("{word} {}", line_list(lines))
}

fn is_mergeable<'a>(first: Node<'a>, hook: Node<'a>) -> bool {
    let has_same_parent = first
        .parent()
        .zip(hook.parent())
        .is_some_and(|(outer, other)| outer.same(other));
    let has_parameters = |hook: Node<'_>| !hook.is(Kind::Block) || !hook.arguments().is_empty();
    has_same_parent
        && has_own_lines(hook)
        && !has_parameters(first)
        && !has_parameters(hook)
        && !first.body().is_some_and(has_heredoc)
}

fn merge<'a>(fix: &mut Corrector<'a>, first: Node<'a>, hook: Node<'a>) {
    let Some(target) = first
        .body()
        .filter(|_| first != hook && is_mergeable(first, hook))
    else {
        return;
    };
    let end = final_end(hook).begin_pos();
    let body = hook
        .body()
        .map_or("", |body| body.range().with_end(end).source());
    fix.insert_after(target, format!("\n{body}"));
    fix.remove(by_whole_lines(hook, true));
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) {
    let language = Language::of(cx);
    if !language.is_example_group(node) {
        return;
    }
    let mut hooks = find_in_scope(language, node, |inner| language.is_hook(inner));
    hooks.retain(|hook| {
        !is_in_class_method(*hook)
            && is_scope_knowable(*hook)
            && !hook.is_method("around")
            && hook_metadata(*hook).is_some()
    });
    let signature = |hook: Node<'a>| (hook.method_name(), hook_scope(hook), hook_metadata(hook));
    for group in repeated_groups(hooks, signature) {
        for hook in &group {
            let message = format!(
                "Do not define multiple `{}` hooks in the same example group (also defined on {}).",
                hook.method_name(),
                lines_text(&other_lines(&group, *hook))
            );
            cx.add(*hook, message, |fix| merge(fix, group[0], *hook));
        }
    }
}

impl<'a> Cop<'a> for ScatteredSetup {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
