use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &[
        "mkdir",
        "makedirs",
        "mkdir_p",
        "mkpath",
        "remove",
        "delete",
        "unlink",
        "remove_file",
        "rm",
        "rmdir",
        "safe_unlink",
        "remove_dir",
        "remove_entry",
        "remove_entry_secure",
        "rm_f",
        "rm_rf",
    ],
    autocorrect: true,
    incompatible: &["Style/MethodCallWithArgsParentheses"],
    make: |_| Box::new(NonAtomicFileOperation),
    ..CopDef::new("Lint/NonAtomicFileOperation")
};

struct NonAtomicFileOperation;

const FORCE_METHODS: &[&str] = &["makedirs", "mkdir_p", "mkpath", "rm_f", "rm_rf"];

fn replacement_method(node: Node<'_>) -> &str {
    match node.method_name() {
        "mkdir" => "mkdir_p",
        "remove" | "delete" | "unlink" | "remove_file" | "rm" | "rmdir" | "safe_unlink" => "rm_f",
        "remove_dir" | "remove_entry" | "remove_entry_secure" => "rm_rf",
        name => name,
    }
}

fn has_force_option(node: Node<'_>, value: Kind) -> bool {
    node.each_node().any(|pair| {
        pair.is(Kind::Pair)
            && pair
                .key()
                .is_some_and(|key| key.is(Kind::Sym) && key.sym(0) == Some("force"))
            && pair.value().is_some_and(|n| n.is(value))
    })
}

fn is_force_method(node: Node<'_>) -> bool {
    node.is_method_in(FORCE_METHODS)
        || node
            .arguments()
            .into_iter()
            .any(|argument| has_force_option(argument, Kind::True))
}

fn is_existence_check(node: Node<'_>) -> bool {
    node.is(Kind::Send)
        && node.is_method_in(&["exist?", "exists?"])
        && node.receiver().is_some_and(|receiver| {
            ["FileTest", "File", "Dir", "Shell"]
                .iter()
                .any(|name| receiver.is_global_const(name))
        })
}

fn last_heredoc_end(node: Node<'_>) -> Option<usize> {
    node.descendants()
        .filter(|n| n.is_any_str())
        .filter_map(|n| n.loc(LocKey::HeredocEnd))
        .map(Range::end_pos)
        .max()
}

fn body_to_end<'a>(cx: &Cx<'a>, node: Node<'a>, end: Range<'a>) -> Range<'a> {
    let begin =
        last_heredoc_end(node).map_or(node.end_pos(), |heredoc| heredoc.max(node.end_pos()));
    cx.range(begin, end.end_pos())
}

fn is_code_after(end: Range<'_>) -> bool {
    let rest = end.src.slice(end.end_pos(), end.src.line_end(end.line()));
    let rest = rest.trim_start_matches(crate::source::is_space);
    !rest.is_blank() && !rest.starts_with('#')
}

fn is_correctable<'a>(cx: &Cx<'a>, node: Node<'a>, conditional: Node<'a>) -> bool {
    if conditional.is_elsif() {
        return false;
    }
    let Some(end) = conditional
        .loc_end()
        .filter(|end| !conditional.is_modifier_form() && is_code_after(*end))
    else {
        return true;
    };
    node.is_parenthesized()
        && last_heredoc_end(node).is_none()
        && !cx.contains_comment(body_to_end(cx, node, end))
}

fn replace_method<'a>(fix: &mut Corrector<'a>, node: Node<'a>) {
    let (Some(receiver), Some(selector)) = (node.receiver(), node.loc_selector()) else {
        return;
    };
    let method = replacement_method(node);
    if let Some(name) = receiver.loc_name() {
        fix.replace(name, "FileUtils");
    }
    fix.replace(selector, method);
    if receiver.const_name().as_deref() == Some("Dir")
        && method == "mkdir_p"
        && node.child_count() == 4
        && let Some(mode) = node.last_argument()
    {
        fix.insert_before(mode, "mode: ");
    }
}

fn correct<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    conditional: Node<'a>,
    condition: Range<'a>,
) {
    fix.remove(
        conditional
            .loc_begin()
            .map_or(condition, |separator| condition.join(separator)),
    );
    if !is_force_method(node) {
        replace_method(fix, node);
    }
    if let Some(end) = conditional.loc_end() {
        let range = body_to_end(cx, node, end);
        fix.remove(if cx.contains_comment(range) {
            end
        } else {
            range
        });
    } else if let Some(keyword) = conditional.loc_keyword() {
        fix.remove(node.range().end().join(keyword.begin()));
    }
}

impl<'a> Cop<'a> for NonAtomicFileOperation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(conditional) = node
            .parent()
            .filter(|parent| parent.is(Kind::If) && node.is_const_receiver())
        else {
            return;
        };
        let Some(condition) = conditional.condition().filter(|condition| {
            !condition.kind().is_operator_keyword() && conditional.else_branch().is_none()
        }) else {
            return;
        };
        if has_force_option(node, Kind::False) {
            return;
        }
        let Some(check) = conditional
            .each_node()
            .find(|n| is_existence_check(*n))
            .filter(|check| check.first_argument() == node.first_argument())
        else {
            return;
        };
        if !is_force_method(node) {
            let message = format!(
                "Use atomic file operation method `FileUtils.{}`.",
                replacement_method(node)
            );
            cx.offense(node, message);
        }
        let Some(keyword) = conditional.loc_keyword() else {
            cx.abort();
            return;
        };
        let range = keyword.begin().join(condition.range().end());
        let message = format!(
            "Remove unnecessary existence check `{}.{}`.",
            check.receiver().map_or("", Node::short_name),
            check.method_name()
        );
        cx.add(range, message, |fix| {
            if is_correctable(cx, node, conditional) {
                correct(cx, fix, node, conditional, range);
            }
        });
    }
}
