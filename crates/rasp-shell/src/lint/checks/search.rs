use super::super::tree::Id;
use super::super::words::literal;
use super::commands::{Arg, Cmd, has_glob, operands, word_span};
use super::streams::whole;
use super::{Lint, Severity};
use crate::ast::{Word, WordPart};
use crate::walk::Node;

const RUN: &[&str] = &["-exec", "-execdir", "-ok", "-okdir"];
const NAMES: &[&str] = &[
    "-name",
    "-iname",
    "-regex",
    "-iregex",
    "-wholename",
    "-iwholename",
];
const ACTIONS: &[&str] = &[
    "-exec", "-execdir", "-delete", "-print", "-print0", "-fls", "-fprint", "-fprint0", "-fprintf",
    "-ls", "-ok", "-okdir", "-printf",
];

fn is_one(arg: Option<&Arg<'_>>, names: &[&str]) -> bool {
    arg.and_then(|(_, word)| literal(word))
        .is_some_and(|text| names.contains(&text.as_str()))
}

pub(super) fn check(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    match cmd.base().as_deref() {
        Some("find") => {
            ungrouped(lint, cmd.rest());
            one_word(lint, cmd.rest());
            script(lint, cmd.rest());
            early(lint, cmd);
        }
        Some("xargs") => {
            let found = operands(cmd.rest(), "0oprtxi:l:e:E:I:J:L:n:P:R:S:s:");
            let flags = found.map_or_else(Vec::new, |(flags, _)| flags);
            for (_, id) in flags.into_iter().filter(|(flag, _)| *flag == 'i') {
                let span = word_span(lint.tree, id);
                lint.span(
                    2267,
                    Severity::Info,
                    span,
                    "`xargs -i` is obsolete. Use `xargs -I{}`.",
                );
            }
        }
        _ => {}
    }
}

fn ungrouped(lint: &mut Lint<'_, '_>, args: &[Arg<'_>]) {
    for six in args.windows(6) {
        if is_one(six.first(), NAMES)
            && is_one(six.get(2), &["-o", "-or"])
            && is_one(six.get(3), NAMES)
            && let Some((id, _)) = six.get(5).filter(|arg| is_one(Some(arg), ACTIONS))
        {
            lint.at(
                2146,
                Severity::Warning,
                *id,
                "This action belongs only to the part after `-o`. Group the names with `\\( \\)`.",
            );
        }
    }
}

fn dynamic(word: &Word) -> bool {
    word.parts.iter().any(|part| match part {
        WordPart::Double(double) => double
            .parts
            .iter()
            .any(|part| !matches!(part, WordPart::Lit(_))),
        WordPart::Lit(_) | WordPart::Single(_) => false,
        _ => true,
    }) || has_glob(word)
}

fn one_word(lint: &mut Lint<'_, '_>, args: &[Arg<'_>]) {
    for three in args.windows(3) {
        let [flag, (_, word), stop] = three else {
            continue;
        };
        let several = dynamic(word)
            || literal(word).is_some_and(|text| text.contains([' ', '|', ';']) && text != ";");
        if is_one(Some(flag), RUN) && several && is_one(Some(stop), &[";", "+"]) {
            lint.at(
                2150,
                Severity::Warning,
                flag.0,
                "`find` runs one program, not shell text. Use `sh -c`.",
            );
        }
    }
}

fn holds_name(parts: &[WordPart]) -> bool {
    parts.iter().any(|part| match part {
        WordPart::Lit(lit) => lit.value.contains("{}"),
        WordPart::Single(text) => text.value.contains("{}"),
        WordPart::Double(double) => holds_name(&double.parts),
        _ => false,
    })
}

fn script(lint: &mut Lint<'_, '_>, args: &[Arg<'_>]) {
    let start = args
        .iter()
        .position(|arg| is_one(Some(arg), RUN))
        .unwrap_or(args.len());
    let mut shell = false;
    let mut code = false;
    for (id, word) in args.iter().skip(start) {
        let text = literal(word);
        if code {
            let span = lint.tree.span(*id);
            if holds_name(&word.parts) {
                lint.span(
                    2156,
                    Severity::Warning,
                    span,
                    "A file name can run as code here. Pass it as an argument: `sh -c '... \"$1\"' _ {}`.",
                );
            }
        }
        code = shell && text.as_deref() == Some("-c");
        shell = match text.as_deref() {
            Some("sh" | "bash" | "dash" | "ksh") => true,
            Some(text) => shell && !code && text.starts_with('-'),
            None => false,
        };
    }
}

fn early(lint: &mut Lint<'_, '_>, cmd: &Cmd<'_>) {
    let tree = lint.tree;
    let last = cmd.words.last().map_or(0, |(id, _)| tree.span(*id).0);
    let Some(Node::Stmt(stmt)) = stmt_of(lint, cmd.id) else {
        return;
    };
    let first = stmt
        .redirs
        .first()
        .filter(|redir| (redir.op_pos.offset() as usize) < last);
    if let Some(redir) = first {
        let span = whole(tree, redir);
        lint.span(
            2227,
            Severity::Warning,
            span,
            "This redirects `find` itself, not the command that it runs.",
        );
    }
}

fn stmt_of<'a>(lint: &Lint<'_, 'a>, id: Id) -> Option<Node<'a>> {
    lint.tree.parent(id).map(|id| lint.tree.node(id))
}
