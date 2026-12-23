use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["merge!"],
    autocorrect: true,
    make: |_| Box::new(RedundantMerge),
    ..CopDef::new("Performance/RedundantMerge")
};

crate::patterns! {
    EACH_WITH_OBJECT = r"(block (send _ :each_with_object _) (args _ $_) ...)";
}

struct RedundantMerge;

fn is_memo_of_each_with_object(node: Node<'_>, receiver: Node<'_>) -> bool {
    let mut variable = Some(receiver);
    while let Some(send) = variable.filter(|send| send.is(Kind::Send)) {
        variable = send.receiver();
    }
    let parent = node.parent();
    let block = parent.and_then(|parent| {
        if parent.is(Kind::Begin) {
            parent.parent()
        } else {
            Some(parent)
        }
    });
    let memo = block.and_then(|block| EACH_WITH_OBJECT.captures(block)?[0].node());
    let name = |node: Option<Node<'_>>| {
        node.and_then(Node::loc_name)
            .map(|name| name.source().to_owned())
    };
    variable.is_some_and(|variable| variable.is(Kind::Lvar))
        && memo.is_some()
        && name(variable) == name(memo)
}

fn assignment(receiver: Node<'_>, pair: Node<'_>) -> Option<String> {
    let (key, value) = (pair.key()?, pair.value()?);
    let colon = if key.is(Kind::Sym) && pair.is_colon() {
        ":"
    } else {
        ""
    };
    let (receiver, key, value) = (receiver.source(), key.source(), value.source());
    Some(format!("{receiver}[{colon}{key}] = {value}"))
}

fn leading_spaces(node: Node<'_>) -> &str {
    let line = node.range().source_line();
    &line[..line.len() - line.trim_start().len()]
}

fn holds_statements(node: Node<'_>) -> bool {
    node.parent().is_none_or(|parent| match parent.kind() {
        Kind::If => !parent.is_ternary(),
        Kind::Def | Kind::Defs => parent.loc(LocKey::End).is_some(),
        Kind::Rescue => parent
            .node(1)
            .is_some_and(|handler| handler.first_line() > node.last_line()),
        kind => {
            parent.is_any_block()
                || matches!(
                    kind,
                    Kind::Begin
                        | Kind::Kwbegin
                        | Kind::While
                        | Kind::Until
                        | Kind::For
                        | Kind::When
                        | Kind::InPattern
                        | Kind::Case
                        | Kind::CaseMatch
                        | Kind::Resbody
                        | Kind::Ensure
                        | Kind::Class
                        | Kind::Sclass
                        | Kind::Module
                )
        }
    })
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let [hash] = node.arguments()[..] else {
        return None;
    };
    let receiver = node.receiver()?;
    let pairs: Vec<_> = hash.child_nodes().collect();
    let count = i64::try_from(pairs.len()).unwrap_or(i64::MAX);
    if !hash.is(Kind::Hash)
        || pairs.is_empty()
        || (count > 1 && !receiver.is_pure())
        || count > cx.config.int("MaxKeyValuePairs").unwrap_or(2)
        || pairs.iter().any(|pair| !pair.is(Kind::Pair))
        || (node.is_value_used() && !is_memo_of_each_with_object(node, receiver))
    {
        return None;
    }
    let assignments: Vec<_> = pairs
        .iter()
        .map(|pair| assignment(receiver, *pair))
        .collect::<Option<_>>()?;
    let message = format!(
        "Use `{}` instead of `{}`.",
        assignments.join("; "),
        node.source()
    );
    let has_heredoc = |node: &Node<'_>| node.descendants().any(Node::is_heredoc);
    let has_text = has_heredoc(&node)
        || node
            .descendants()
            .any(|child| child.is_any_str() && child.is_multiline());
    let parent = node.parent().filter(|_| count > 1);
    let modifier = parent.filter(|parent| {
        parent.is_any(&[Kind::If, Kind::While, Kind::Until]) && parent.is_modifier_form()
    });
    let loses_heredoc = has_heredoc(&node)
        && (node.is_multiline()
            || modifier.is_some()
            || pairs[..pairs.len() - 1].iter().any(has_heredoc));
    let is_fixable = !loses_heredoc && (count == 1 || holds_statements(node));
    let assigned = |padding: &str| {
        let joined = assignments.join("\n");
        if has_text {
            assignments.join(&format!("\n{padding}"))
        } else {
            joined.replace('\n', &format!("\n{padding}"))
        }
    };
    cx.add(node, message, |fix| {
        if !is_fixable {
            return;
        }
        let leading = leading_spaces(node);
        let Some(modifier) = modifier else {
            let text = parent.map_or_else(|| assignments.join("\n"), |_| assigned(leading));
            fix.replace(node, text);
            return;
        };
        let indent = spaces(cx.indentation_width());
        let body = assigned(&format!("{indent}{leading}"));
        let keyword = modifier.loc_keyword().map_or("", Range::source);
        let condition = modifier.condition().map_or("", Node::source);
        fix.replace(
            modifier,
            format!("{keyword} {condition}\n{leading}{indent}{body}\n{leading}end"),
        );
    });
    Some(())
}

impl<'a> Cop<'a> for RedundantMerge {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
