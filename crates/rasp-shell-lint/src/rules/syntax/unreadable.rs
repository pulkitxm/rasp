use rasp_shell::ast::{Command, IfClause, TestExpr, WordPart};
use rasp_shell::{Slip, Stop, Token};

use super::conditions::{self, Piece};
use super::directives;
use crate::commands::Call;
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Role, Tree, offset};

#[derive(Debug)]
pub(crate) struct Unreadable {
    pub(crate) until: usize,
    pub(crate) stop: Option<Stop>,
    pub(crate) slips: Vec<(Slip, (usize, usize))>,
}

pub(crate) fn find(script: &Script<'_>) -> Option<Unreadable> {
    script
        .named(&["["])
        .filter(|call| call.at == 0)
        .filter_map(|call| broken_test(script, call))
        .chain(directives::stops(script))
        .min_by_key(|unreadable| unreadable.until)
}

fn broken_test<'a>(script: &Script<'a>, call: &Call<'a>) -> Option<Unreadable> {
    let args = call.args();
    let last = args.iter().position(|arg| arg.is("]"));
    if let Some(extra) = last.and_then(|at| args.get(at + 1)) {
        let start = script.span(extra.id).0;
        return Some(Unreadable {
            until: start,
            stop: None,
            slips: vec![
                (Slip::Extra, (start, start)),
                (Slip::AfterTest, (start, start)),
            ],
        });
    }
    let glued = glued_bracket(script, call);
    let at = glued.or_else(|| read(script, call).failed)?;
    let start = script.span(call.id).0;
    Some(Unreadable {
        until: at,
        stop: Some(Stop {
            at,
            open: around(script, call.id).into_iter().chain([start]).collect(),
            text: "this test cannot be read, an operator or a space may be missing".to_owned(),
        }),
        slips: glued
            .map(|at| (Slip::GluedBracket, (at, at)))
            .into_iter()
            .collect(),
    })
}

pub(crate) fn reads_differently(tree: &Tree<'_>, text: &str) -> bool {
    tree.ids().any(|id| match tree.node(id) {
        Some(Node::Command(Command::Call(call))) => call.args.first().is_some_and(|word| {
            let rest = text.get(offset(word.pos())..).unwrap_or_default();
            rest.strip_prefix(['{', '!'])
                .is_some_and(|rest| !rest.starts_with(char::is_whitespace))
        }),
        Some(Node::Command(Command::Func(function))) => {
            let has_commands = matches!(
                function.body.cmd,
                None | Some(Command::Call(_) | Command::Decl(_) | Command::Let(_))
            );
            has_commands
                || !function.rsrv_word
                    && function
                        .names
                        .first()
                        .is_none_or(|name| !rasp_shell::names_function(&name.value))
        }
        Some(Node::Command(Command::If(clause))) => {
            clause.cond.is_empty() || has_empty_branch(clause)
        }
        Some(Node::Command(Command::While(clause))) => {
            clause.cond.is_empty() || clause.body.stmts.is_empty()
        }
        Some(Node::Command(Command::For(clause))) => clause.body.stmts.is_empty(),
        Some(Node::Command(Command::Block(block))) => block.stmts.is_empty(),
        Some(Node::Command(Command::Subshell(group))) => group.stmts.is_empty(),
        Some(Node::Elem(elem)) => {
            let rest = text.get(offset(elem.pos())..).unwrap_or_default();
            let key = rest.trim_start_matches('[').split(']').next();
            key.is_some_and(|key| {
                key.contains('.') && key.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'.'))
            })
        }
        Some(Node::Test(TestExpr::Word(word))) => {
            let rest = text.get(offset(word.pos())..).unwrap_or_default();
            rest.starts_with('!')
        }
        Some(Node::Command(Command::TestDecl(declared))) => text
            .get(offset(declared.body.position)..)
            .is_some_and(|rest| rest.starts_with("{\r")),
        Some(Node::Redirect(redirect)) => redirect.is_hdoc() && !redirect.close_pos().is_valid(),
        _ => false,
    })
}

fn has_empty_branch(clause: &IfClause) -> bool {
    clause.then.is_empty() || clause.els.as_deref().is_some_and(has_empty_branch)
}

pub(super) fn around(script: &Script<'_>, id: Id) -> Option<usize> {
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

struct Outcome {
    glued: Vec<usize>,
    failed: Option<usize>,
}

fn read<'a>(script: &Script<'a>, call: &Call<'a>) -> Outcome {
    let (pieces, end) = conditions::pieces(script, call).unwrap_or_default();
    let mut reader = Reader {
        pieces,
        at: 0,
        glued: Vec::new(),
        is_alone: false,
    };
    let is_read = reader.pieces.is_empty() || reader.any() && reader.at == reader.pieces.len();
    let failed = reader.pieces.get(reader.at).map_or_else(
        || end + 1,
        |piece| piece.span.0 + usize::from(piece.is_quoted && reader.is_alone),
    );
    Outcome {
        glued: reader.glued,
        failed: (!is_read).then_some(failed),
    }
}

pub(super) fn is_glued(script: &Script<'_>, test: Id) -> bool {
    script
        .call(test)
        .is_some_and(|call| call.is(&["["]) && !read(script, call).glued.is_empty())
}

pub(super) fn missing_spaces(script: &Script<'_>, found: &mut Found) {
    let mut add = |span| found.add(1035, span, "a space is missing here");
    for call in script.own_calls().filter(|call| call.at == 0) {
        if call.name == "[" {
            for at in read(script, call).glued {
                add((at, at));
            }
        } else if let [first, .., last] = call.words.as_slice()
            && first.starts_with("[")
            && (last.is("]") || last.is("]]"))
        {
            let start = script.span(first.id).0;
            let signs = if script.source(first.id).starts_with("[[") {
                2
            } else {
                1
            };
            add((start, start + signs));
        }
    }
}

struct Reader<'a> {
    pieces: Vec<Piece<'a>>,
    at: usize,
    glued: Vec<usize>,
    is_alone: bool,
}

impl<'a> Reader<'a> {
    fn takes(&mut self, wanted: impl Fn(&Piece<'a>) -> bool) -> bool {
        let is_there = self.pieces.get(self.at).is_some_and(wanted);
        self.at += usize::from(is_there);
        is_there
    }

    fn splits(&mut self, len: impl Fn(&Piece<'a>) -> Option<usize>) -> bool {
        let Some(piece) = self.pieces.get_mut(self.at) else {
            return false;
        };
        let Some(len) = len(piece) else {
            return false;
        };
        self.glued.push(piece.split(len));
        true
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
        self.is_alone = false;
        while self.takes(|piece| piece.is(&["!"]))
            || self
                .splits(|piece| (piece.starts_glued("!") && !piece.starts_glued("!=")).then_some(1))
        {
        }
        if self.takes(|piece| piece.is(&["(", "\\("]))
            || self.splits(|piece| piece.starts_glued("\\(").then_some(2))
        {
            return self.any() && self.takes(|piece| piece.is(&[")", "\\)"]));
        }
        if self.takes(Piece::is_unary) || self.splits(Piece::glued_unary) {
            return self.takes(Piece::is_word);
        }
        if !self.takes(Piece::is_word) {
            return false;
        }
        if self.splits(Piece::glued_binary) {
            return self.takes(Piece::is_word);
        }
        if !self.takes(Piece::is_binary) {
            self.is_alone = true;
            return true;
        }
        if let [.., operator, next] = self.pieces.get(..=self.at).unwrap_or_default()
            && operator.span.1 == next.span.0
        {
            self.glued.push(next.span.0);
        }
        self.takes(Piece::is_word)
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
            ("[ a = ]", "1:8-1:8"),
            ("[ $a = b -o ]", "1:14-1:14"),
            ("[ $a -a ]", "1:10-1:10"),
            ("[ -f \"a\" \"b\" ]", "1:10-1:10"),
            ("[ a > b 2>&1 ]", "1:9-1:9"),
            ("[ $a = b 'c' ]", "1:10-1:10"),
            ("[ $a= b ]", "1:7-1:7"),
        ] {
            assert_eq!(places(1072, "bash", text), [end], "{text}");
            assert_eq!(places(1073, "bash", text), ["1:1-1:1"], "{text}");
        }
        let text = "if $(a) || \\\n  [ $(b | c '-d') > /dev/null 2>&1 ]; then\n  if [ $(e) ]; then f; fi\nfi";
        assert_eq!(places(1072, "bash", text), ["2:31-2:31"]);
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
