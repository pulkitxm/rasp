use rasp_shell::ast::{Command, WordPart};
use rasp_shell::{Slip, Stop, Token};

use super::conditions::{self, Piece};
use crate::commands::Call;
use crate::script::Script;
use crate::tree::{Id, Node, Role, Tree, offset};

#[derive(Debug)]
pub(crate) struct Unreadable {
    pub(crate) stop: Stop,
    pub(crate) slips: Vec<(Slip, (usize, usize))>,
}

pub(crate) fn find(script: &Script<'_>) -> Option<Unreadable> {
    script
        .named(&["["])
        .filter(|call| call.at == 0)
        .filter_map(|call| {
            let glued = glued_bracket(script, call);
            let at = glued.or_else(|| failure(script, call))?;
            let start = script.span(call.id).0;
            Some(Unreadable {
                stop: Stop {
                    at,
                    open: around(script, call.id).into_iter().chain([start]).collect(),
                    text: "this test cannot be read, an operator or a space may be missing"
                        .to_owned(),
                },
                slips: glued
                    .map(|at| (Slip::GluedBracket, (at, at)))
                    .into_iter()
                    .collect(),
            })
        })
        .min_by_key(|unreadable| unreadable.stop.at)
}

pub(crate) fn reads_differently(tree: &Tree<'_>, text: &str) -> bool {
    tree.ids().any(|id| match tree.node(id) {
        Some(Node::Command(Command::Call(call))) => call.args.first().is_some_and(|word| {
            let rest = text.get(offset(word.pos())..).unwrap_or_default();
            rest.strip_prefix(['{', '!'])
                .is_some_and(|rest| !rest.starts_with(char::is_whitespace))
        }),
        Some(Node::Command(Command::Func(function))) if !function.rsrv_word => {
            let has_commands = matches!(
                function.body.cmd,
                None | Some(Command::Call(_) | Command::Decl(_) | Command::Let(_))
            );
            has_commands
                || function
                    .names
                    .first()
                    .is_none_or(|name| !rasp_shell::names_function(&name.value))
        }
        _ => false,
    })
}

fn around(script: &Script<'_>, id: Id) -> Option<usize> {
    let tree = &script.tree;
    tree.ancestors(id)
        .find(|id| {
            tree.role(*id) == Role::Elif
                || matches!(
                    tree.node(*id),
                    Some(
                        Node::Command(
                            Command::If(_)
                                | Command::While(_)
                                | Command::For(_)
                                | Command::Case(_)
                                | Command::Block(_)
                                | Command::Subshell(_)
                                | Command::Func(_)
                                | Command::TestDecl(_)
                        ) | Node::Part(WordPart::Cmd(_) | WordPart::Proc(_))
                    )
                )
        })
        .map(|id| script.span(id).0)
}

fn glued_bracket<'a>(script: &Script<'a>, call: &Call<'a>) -> Option<usize> {
    if call.args().last().is_some_and(|last| last.is("]")) {
        return None;
    }
    let mut last = call;
    let mut stmt = call.stmt;
    loop {
        let (_, end) = script.span(last.args().last()?.id);
        let word = script.word_of(last.args().last()?.id)?;
        if let Some(WordPart::Lit(lit)) = word.parts.last()
            && lit.value.ends_with(']')
            && !lit.value.ends_with("\\]")
            && !lit.value.contains('[')
        {
            return (lit.value != "]" || word.parts.len() > 1).then_some(end);
        }
        let command = script.tree.parent(stmt)?;
        let is_joined = matches!(script.tree.node(command), Some(Node::Command(Command::Binary(binary)))
            if matches!(binary.op, Token::AndAnd | Token::OrOr));
        if !is_joined || script.tree.role(stmt) != Role::Left {
            return None;
        }
        stmt = script.tree.children(command).nth(1)?;
        last = script.call_of(stmt)?;
        if last.name == "[" {
            return None;
        }
    }
}

fn failure<'a>(script: &Script<'a>, call: &Call<'a>) -> Option<usize> {
    let (pieces, end) = conditions::pieces(script, call)?;
    if pieces.is_empty() {
        return None;
    }
    let mut reader = Reader {
        pieces: &pieces,
        at: 0,
    };
    if reader.any() && reader.at == pieces.len() {
        return None;
    }
    let before = reader.at.checked_sub(1).and_then(|at| pieces.get(at));
    Some(match (pieces.get(reader.at), before) {
        (Some(piece), Some(before)) if piece.is_redirect() => before.span.1,
        (Some(piece), _) => piece.span.0 + usize::from(piece.is_quoted),
        _ => end,
    })
}

struct Reader<'p> {
    pieces: &'p [Piece],
    at: usize,
}

impl Reader<'_> {
    fn takes(&mut self, wanted: impl Fn(&Piece) -> bool) -> bool {
        let is_there = self.pieces.get(self.at).is_some_and(wanted);
        self.at += usize::from(is_there);
        is_there
    }

    fn any(&mut self) -> bool {
        loop {
            if !self.one() {
                return false;
            }
            if !self.takes(|piece| piece.is(&["-a", "-o"])) {
                return true;
            }
        }
    }

    fn one(&mut self) -> bool {
        while self.takes(|piece| piece.is(&["!"])) {}
        if self.takes(|piece| piece.is(&["(", "\\("])) {
            return self.any() && self.takes(|piece| piece.is(&[")", "\\)"]));
        }
        if self.takes(Piece::is_unary) {
            return self.takes(Piece::is_word);
        }
        if !self.takes(Piece::is_word) {
            return false;
        }
        !self.takes(Piece::is_binary) || self.takes(Piece::is_word)
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn a_test_that_cannot_be_read_ends_the_reading() {
        for (text, end) in [
            ("[ a b ]", "1:5-1:5"),
            ("[ -f a b ]", "1:8-1:8"),
            ("[ a = ]", "1:7-1:7"),
            ("[ $a = b -o ]", "1:13-1:13"),
            ("[ a > b 2>&1 ]", "1:8-1:8"),
        ] {
            assert_eq!(places(1072, "bash", text), [end], "{text}");
            assert_eq!(places(1073, "bash", text), ["1:1-1:1"], "{text}");
        }
        let text = "if $(a) || \\\n  [ $(b | c '-d') > /dev/null 2>&1 ]; then\n  if [ $(e) ]; then f; fi\nfi";
        assert_eq!(places(1072, "bash", text), ["2:30-2:30"]);
        let text = "if [ $a = b]; then c; fi";
        assert_eq!(places(1020, "bash", text), ["1:13-1:13"]);
        assert_eq!(places(1072, "bash", text), ["1:13-1:13"]);
        assert_eq!(places(1009, "bash", text), ["1:1-1:1"]);
        assert_eq!(places(1020, "bash", "[ $a = b && $c = d]"), ["1:20-1:20"]);
        assert_eq!(places(1072, "bash", "[ $a \"$b\" c ]"), ["1:7-1:7"]);
        assert_eq!(
            places(1072, "bash", "[ a ] && $(a) || [ b c ]; [ d e ]"),
            ["1:22-1:22"]
        );
        for text in [
            "[ ]",
            "[ a ]",
            "[ ! -f a -a \\( b -o -z c \\) ]",
            "[ $a -nt b ]",
            "[ a \\> b ]",
            "[ a = b ] || [ c ] >d 2>&1",
            "[ \"$@\" ]",
            "[ -n a ] && b[1]=c",
            "[ $a = [b] ]",
            "[ -t 1 ]",
            "[ $a \">\" b ]",
            "[ a == b && c == d ]",
        ] {
            assert_eq!(places(1072, "bash", text), [""; 0], "{text}");
        }
    }
}
