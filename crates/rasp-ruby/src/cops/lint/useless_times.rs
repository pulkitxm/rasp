use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::is_space;
use crate::util::{by_whole_lines, is_blank, signed};
use crate::variables::capture_names;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["times"],
    autocorrect: true,
    make: |_| Box::new(UselessTimes),
    ..CopDef::new("Lint/UselessTimes")
};

struct UselessTimes;

fn times_call(node: Node<'_>) -> Option<(i128, Option<&str>)> {
    let receiver = node.receiver().filter(|receiver| receiver.is(Kind::Int))?;
    let count = receiver.child(0).int()?;
    match node.arguments().as_slice() {
        [] => Some((count, None)),
        [pass] if pass.is(Kind::BlockPass) => {
            let symbol = pass.node(0).filter(|symbol| symbol.is(Kind::Sym))?;
            Some((count, symbol.sym(0)))
        }
        _ => None,
    }
}

fn is_on_own_line(node: Node<'_>) -> bool {
    let src = node.src();
    src.slice(src.line_start(node.first_line()), node.begin_pos())
        .chars()
        .all(is_space)
}

fn has_code_after(node: Node<'_>) -> bool {
    let src = node.src();
    src.slice(node.end_pos(), src.line_end(node.last_line()))
        .trim_start_matches(is_space)
        .starts_with(|c| c != '#')
}

fn block_argument(node: Node<'_>) -> Option<&str> {
    match node.arguments().as_slice() {
        [argument] if argument.is(Kind::Arg) => argument.sym(0),
        _ => None,
    }
}

fn orphans_control_keyword<'a>(block: Node<'a>, body: Node<'a>) -> bool {
    body.each_node()
        .filter(|node| node.is_any(&[Kind::Next, Kind::Break, Kind::Redo]))
        .any(|control| {
            !control
                .ancestors()
                .take_while(|ancestor| !ancestor.same(block))
                .any(|ancestor| {
                    ancestor.is_any_block()
                        || ancestor.is_any(&[Kind::While, Kind::Until, Kind::For])
                })
        })
}

fn needs_block(body: Node<'_>) -> bool {
    body.is_any(&[Kind::Rescue, Kind::Ensure]) || body.each_node().any(Node::is_heredoc)
}

fn writes(body: Node<'_>, name: &str) -> bool {
    body.each_node().any(|node| match node.kind() {
        Kind::Lvasgn | Kind::MatchVar => node.sym(0) == Some(name),
        Kind::MatchWithLvasgn => node
            .node(0)
            .is_some_and(|regexp| capture_names(regexp).contains(&name)),
        kind => kind.is_argument() && node.sym(0) == Some(name),
    })
}

fn is_replaceable(reference: Node<'_>) -> bool {
    !reference.parent().is_some_and(|parent| {
        parent.is(Kind::Pin) || parent.is(Kind::Pair) && parent.is_value_omission()
    }) && !reference.ancestors().any(|n| n.is(Kind::Defined))
}

fn substituted(body: Node<'_>, name: &str) -> Option<String> {
    let mut references: Vec<_> = body
        .each_node()
        .filter(|node| node.is(Kind::Lvar) && node.child(0).sym() == Some(name))
        .collect();
    if !references
        .iter()
        .all(|reference| is_replaceable(*reference))
    {
        return None;
    }
    references.sort_by_key(|reference| reference.range());
    let mut out = String::new();
    let mut at = body.begin_pos();
    for reference in references {
        out.push_str(body.src().slice(at, reference.begin_pos()));
        out.push('0');
        at = reference.end_pos();
    }
    out.push_str(body.src().slice(at, body.end_pos()));
    Some(out)
}

fn unindented(line: &str, column: usize, shift: usize, is_flexible: bool) -> String {
    let indentation = line.chars().take_while(|&c| is_blank(c)).count();
    let excess = indentation.saturating_sub(column).min(shift);
    if indentation < column || (excess < shift && !is_flexible) {
        return line.to_owned();
    }
    format!("{}{}", &line[..column], &line[column + excess..])
}

fn fix_indentation(source: &str, node: Node<'_>, body: Node<'_>) -> String {
    let column = node.column();
    let shift = usize::try_from(signed(body.column()) - signed(column));
    let is_flexible = body.range().begins_its_line();
    let mut lines = source.trim_end_matches('\n').split('\n');
    let first = lines.next().unwrap_or_default().to_owned();
    let rest = lines.map(|line| match shift {
        Ok(shift) => unindented(line, column, shift, is_flexible),
        Err(_) => line.to_owned(),
    });
    std::iter::once(first)
        .chain(rest)
        .collect::<Vec<_>>()
        .join("\n")
}

fn correct_block<'a>(fix: &mut Corrector<'a>, node: Node<'a>, body: Node<'a>) {
    let name = block_argument(node);
    if node.arguments().len() > usize::from(name.is_some())
        || orphans_control_keyword(node, body)
        || needs_block(body)
        || name.is_some_and(|name| writes(body, name))
    {
        return;
    }
    let source = match name {
        Some(name) => substituted(body, name),
        None => Some(body.source().to_owned()),
    };
    if let Some(source) = source {
        fix.replace(node, fix_indentation(&source, node, body));
    }
}

impl<'a> Cop<'a> for UselessTimes {
    fn on_node(&mut self, call: Node<'a>, cx: &Cx<'a>) {
        let Some((count, method)) = times_call(call).filter(|(count, _)| *count <= 1) else {
            return;
        };
        let node = call.block_node().unwrap_or(call);
        let message = format!("Useless call to `{count}.times` detected.");
        cx.add(node, message, |fix| {
            if !is_on_own_line(node) || node.parent().is_some_and(|parent| parent.is(Kind::Send)) {
                return;
            }
            let body = node.body().filter(|_| node.is(Kind::Block));
            if count < 1 || (node.is(Kind::Block) && body.is_none()) {
                if !has_code_after(node) {
                    fix.remove(by_whole_lines(node, true));
                }
            } else if let Some(method) = method {
                fix.replace(node, method);
            } else if let Some(body) = body {
                correct_block(fix, node, body);
            }
        });
    }
}
