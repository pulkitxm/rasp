use rasp_shell::Token;
use rasp_shell::ast::{ArithmExpr, Command, Loop, Redirect, SubstForm, WordPart};

use super::{Notes, whole_stmt};
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Role, offset};
use crate::words;

pub(super) fn commands(script: &Script<'_>, found: &mut Found) {
    let Some(mut notes) = Notes::of(script, found) else {
        return;
    };
    for (id, command) in script.commands() {
        let span = script.span(id);
        let (start, _) = span;
        match command {
            Command::For(clause) if matches!(clause.header, Loop::CStyle(_)) => {
                notes.add(3005, (start, start + 3), "the loop for ((...))");
            }
            Command::For(clause) if clause.select => {
                notes.add(3008, (start, start + 6), "the loop select");
            }
            Command::Arithm(_) => notes.add(3006, span, "the command ((...))"),
            Command::Test(_) => notes.unless_busybox(3010, span, "the test [[ ... ]]"),
            Command::Binary(binary) if binary.op == Token::OrAnd => {
                let at = offset(binary.op_pos);
                notes.add(3029, (at, at + 2), "the pipe |&");
            }
            Command::Coproc(_) => {
                let whole = script
                    .tree
                    .parent(id)
                    .map_or(span, |stmt| whole_stmt(script, stmt));
                notes.add(3032, whole, "the command coproc");
            }
            Command::Func(func)
                if func
                    .names
                    .iter()
                    .any(|name| !words::is_name(words::name(name))) =>
            {
                notes.add(
                    3033,
                    (start, offset(func.body.end())),
                    "a function name with other characters than letters, digits and _",
                );
            }
            _ => {}
        }
    }
    for (id, part) in script.parts() {
        let span = script.span(id);
        match part {
            WordPart::Proc(_) => {
                notes.unless_busybox(3001, span, "a process substitution <(...) or >(...)");
            }
            WordPart::Double(quoted) if quoted.dollar => {
                notes.add(3004, span, "a translated text $\"...\"");
            }
            WordPart::Arithm(arithm) if arithm.bracket => {
                notes.add(3007, span, "the calculation $[...]");
            }
            WordPart::Cmd(subst) => {
                let [stmt] = subst.stmts.as_slice() else {
                    continue;
                };
                if stmt.cmd.is_none()
                    && stmt
                        .redirs
                        .first()
                        .is_some_and(|redirect| redirect.op == Token::RdrIn)
                {
                    match subst.form {
                        SubstForm::Parens => notes.add(3034, span, "the short form $(< file)"),
                        SubstForm::Backquotes => {
                            notes.add(3035, span, "the short form `< file`");
                        }
                        SubstForm::TempFile | SubstForm::ReplyVar => {}
                    }
                }
            }
            _ => {}
        }
    }
}

pub(super) fn redirects(script: &Script<'_>, found: &mut Found) {
    let Some(mut notes) = Notes::of(script, found) else {
        return;
    };
    for (_, redirect) in script.redirects() {
        redirected(&mut notes, redirect);
    }
}

fn redirected(notes: &mut Notes<'_, '_, '_>, redirect: &Redirect) {
    let at = offset(redirect.op_pos);
    let end = offset(redirect.word.end());
    let span = (offset(redirect.pos()), end);
    let fd = redirect.fd.as_ref().map(words::name);
    let target = words::literal(&redirect.word);
    match redirect.op {
        Token::WordHdoc => notes.add(3011, (at, at + 3), "the input text <<<"),
        Token::RdrAll => notes.unless_busybox(3020, (at, end), "the redirection &>"),
        Token::DplOut
            if fd.is_none()
                && target.as_deref().is_some_and(|target| {
                    !target
                        .bytes()
                        .all(|byte| byte.is_ascii_digit() || byte == b'-')
                }) =>
        {
            notes.add(3021, (at, end), "the redirection >& to a file");
        }
        _ => {}
    }
    if fd.is_some_and(|fd| fd.starts_with('{')) {
        notes.add(3022, span, "a file descriptor with a name");
    }
    if fd.is_some_and(|fd| fd.len() > 1 && fd.bytes().all(|byte| byte.is_ascii_digit())) {
        notes.add(3023, span, "a file descriptor above 9");
    }
    if redirect.is_hdoc() || redirect.op == Token::WordHdoc {
        return;
    }
    let after = usize::from(redirect.op == Token::RdrAll);
    let text = words::with_holes(&redirect.word, '\0');
    if text.starts_with("/dev/tcp") || text.starts_with("/dev/udp") {
        notes.add(3025, (at + after, end), "a network connection as a file");
    }
    if words::is_glob(&redirect.word) {
        notes.add(3031, (at + after, end), "a redirection to a file pattern");
    }
}

pub(super) fn values(script: &Script<'_>, found: &mut Found) {
    let Some(mut notes) = Notes::of(script, found) else {
        return;
    };
    for id in script.tree.ids() {
        match script.tree.node(id) {
            Some(Node::Arithm(expr)) if is_plain_arithmetic(script, id) => {
                arithmetic(&mut notes, expr);
            }
            Some(Node::Array(_)) => notes.add(3030, script.span(id), "an array"),
            Some(Node::Assign(assign)) if assign.append => {
                let (start, _) = script.span(id);
                let length = script.source(id).find("+=").unwrap_or_default();
                notes.add(3024, (start, start + length), "the assignment with +=");
            }
            _ => {}
        }
    }
}

fn is_plain_arithmetic(script: &Script<'_>, id: Id) -> bool {
    let tree = &script.tree;
    let top = tree
        .with_ancestors(id)
        .take_while(|id| matches!(tree.node(*id), Some(Node::Arithm(_))))
        .last()
        .unwrap_or(id);
    !matches!(
        tree.role(top),
        Role::ParamIndex | Role::SliceOffset | Role::SliceLength
    ) && !tree
        .parent(top)
        .is_some_and(|parent| matches!(tree.node(parent), Some(Node::Command(Command::Let(_)))))
}

fn arithmetic(notes: &mut Notes<'_, '_, '_>, expr: &ArithmExpr) {
    match expr {
        ArithmExpr::Unary(unary) if matches!(unary.op, Token::AddAdd | Token::SubSub) => {
            let at = offset(unary.op_pos);
            let what = format!("the operator {}", unary.op.text());
            notes.add(3018, (at, at + 2), &what);
        }
        ArithmExpr::Binary(binary) if binary.op == Token::Power => {
            let start = offset(binary.x.end());
            let between = notes
                .script
                .text
                .get(start..offset(binary.y.pos()))
                .and_then(|text| text.find("**"));
            if let Some(at) = between {
                notes.add(3019, (start + at, start + at + 2), "the operator **");
            }
        }
        ArithmExpr::Word(word) => {
            let Some(WordPart::Lit(lit)) = word.parts.first() else {
                return;
            };
            let Some((base, digits)) = lit.value.split_once('#') else {
                return;
            };
            if !base.is_empty() && base.bytes().all(|byte| byte.is_ascii_digit()) {
                let digits = digits.bytes().take_while(u8::is_ascii_alphanumeric).count();
                let start = offset(lit.pos);
                notes.add(
                    3052,
                    (start, start + base.len() + 1 + digits),
                    "a number with a base in front of #",
                );
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn commands_of_bash_are_named() {
        for (code, text, place) in [
            (3001, "cat <(ls)", "1:5-1:10"),
            (3004, "echo $\"a\"", "1:6-1:10"),
            (3005, "for ((;;)); do :; done", "1:1-1:4"),
            (3006, "((a=1)) >x", "1:1-1:8"),
            (3007, "echo \"$[1+2]\"", "1:7-1:13"),
            (3008, "select a; do :; done", "1:1-1:7"),
            (3010, "[[ a ]] && b", "1:1-1:8"),
            (3029, "a |& b", "1:3-1:5"),
            (3032, "coproc cat", "1:1-1:11"),
            (3033, "a-b() { :; }", "1:1-1:13"),
            (3034, "echo $(<f)", "1:6-1:11"),
            (3035, "echo `<f`", "1:6-1:10"),
        ] {
            assert_eq!(places(code, "sh", text), [place], "{code}");
            assert_eq!(places(code, "dash", text), [place], "{code}");
            assert_eq!(places(code, "ksh", text), [""; 0], "{code}");
        }
        assert_eq!(places(3010, "busybox", "[[ a ]]"), [""; 0]);
        assert_eq!(places(3034, "sh", "echo $(<f cat) $(ls)"), [""; 0]);
    }

    #[test]
    fn redirections_of_bash_are_named() {
        for (code, text, place) in [
            (3011, "cat <<< a", "1:5-1:8"),
            (3020, "a &> b; a &>> b", "1:3-1:7"),
            (3021, "a >& b; a >&2; a 2>&-; a >&$x", "1:3-1:7"),
            (3022, "exec {fd}> a", "1:6-1:13"),
            (3023, "a 10> b; a 2> b", "1:3-1:8"),
            (3025, "a 3< /dev/tcp/$b/1", "1:4-1:19"),
            (3031, "a > *.b; a > b", "1:3-1:8"),
        ] {
            assert_eq!(places(code, "sh", text), [place], "{code}");
        }
    }

    #[test]
    fn values_of_bash_are_named() {
        for (code, text, place) in [
            (3018, "echo $((a++)) ${a:i++}", "1:10-1:12"),
            (3019, "echo $((a ** 2))", "1:11-1:13"),
            (3024, "a[1]+=2; a=1", "1:1-1:5"),
            (3030, "a=(1 2)", "1:3-1:8"),
            (3052, "echo $((10#$a + 0x1f))", "1:9-1:12"),
        ] {
            assert_eq!(places(code, "sh", text), [place], "{code}");
        }
    }
}
