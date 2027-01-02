use rasp_shell::Token;
use rasp_shell::ast::{Command, Redirect, WordPart};

use super::names::PROGRAMS;
use crate::found::Found;
use crate::script::Script;
use crate::tree::{Id, Node, Role, offset};
use crate::words;

const INPUT: u32 = 0;
const OUTPUT: u32 = 1;
const ERRORS: u32 = 2;

fn opened(redirect: &Redirect) -> Option<Vec<u32>> {
    let named = redirect.fd.as_ref().map(words::name);
    let without_number: &[u32] = match redirect.op {
        Token::RdrIn | Token::Hdoc | Token::DashHdoc | Token::WordHdoc => &[INPUT],
        Token::RdrOut | Token::AppOut | Token::RdrClob | Token::AppClob => &[OUTPUT],
        Token::RdrAll | Token::RdrAllClob | Token::AppAll | Token::AppAllClob => &[OUTPUT, ERRORS],
        Token::DplOut => {
            let is_number = words::literal(&redirect.word)
                .is_some_and(|text| text.chars().all(|c| c.is_ascii_digit() || c == '-'));
            if named.is_some() || is_number {
                return None;
            }
            &[OUTPUT, ERRORS]
        }
        Token::DplIn => return None,
        _ => &[],
    };
    Some(match named.map(str::parse) {
        None => without_number.to_vec(),
        Some(Ok(number)) => vec![number],
        Some(Err(_)) => Vec::new(),
    })
}

fn runs_commands(script: &Script<'_>, redirect: Id) -> bool {
    script.tree.inside(redirect).any(|id| {
        matches!(
            script.tree.node(id),
            Some(Node::Part(WordPart::Cmd(_) | WordPart::Proc(_)))
        )
    })
}

fn writes_to_process(redirect: &Redirect) -> bool {
    redirect
        .word
        .parts
        .iter()
        .any(|part| matches!(part, WordPart::Proc(_)))
}

fn beside_pipe(script: &Script<'_>, stmt: Id, side: Role) -> Option<Token> {
    let mut at = stmt;
    loop {
        let pipe = script.tree.parent(at)?;
        let Some(Node::Command(Command::Binary(binary))) = script.tree.node(pipe) else {
            return None;
        };
        if !script.is_pipe(pipe) {
            return None;
        }
        if script.tree.role(at) == side {
            return Some(binary.op);
        }
        at = script.tree.parent(pipe)?;
    }
}

fn mark(script: &Script<'_>, id: Id, redirect: &Redirect) -> (usize, usize) {
    if matches!(redirect.op, Token::Hdoc | Token::DashHdoc) {
        return script
            .tree
            .children(id)
            .next()
            .map_or_else(|| script.span(id), |word| script.span(word));
    }
    let text = redirect.op.text();
    let start = offset(redirect.op_pos);
    (
        start + usize::from(text.starts_with('&')),
        start + text.len(),
    )
}

pub(super) fn competing(script: &Script<'_>, found: &mut Found) {
    for (stmt, _) in script.stmts().filter(|(_, stmt)| !stmt.redirs.is_empty()) {
        let all: Vec<(Id, &Redirect)> = script
            .tree
            .children(stmt)
            .filter_map(|id| match script.tree.node(id)? {
                Node::Redirect(redirect) => Some((id, redirect)),
                _ => None,
            })
            .collect();
        for (id, redirect) in &all {
            let target = words::literal(&redirect.word);
            if let Some(name) =
                target.filter(|name| name != "file" && PROGRAMS.contains(&name.as_ref()))
                && !matches!(redirect.op, Token::Hdoc | Token::DashHdoc | Token::WordHdoc)
            {
                found.add(
                    2238,
                    script
                        .tree
                        .children(*id)
                        .next()
                        .map_or((0, 0), |word| script.span(word)),
                    format!("this is a file with the name {name}, a pipe runs the program"),
                );
            }
        }
        let redirects: Option<Vec<(Id, &Redirect, Vec<u32>)>> = all
            .iter()
            .map(|(id, redirect)| Some((*id, *redirect, opened(redirect)?)))
            .collect();
        let Some(redirects) = redirects else {
            continue;
        };
        for (id, redirect, streams) in &redirects {
            if redirects.iter().any(|(other, _, others)| {
                other != id && streams.iter().any(|stream| others.contains(stream))
            }) {
                found.add(
                    2261,
                    mark(script, *id, redirect),
                    "one stream is sent to several places here, and only the last one counts",
                );
            }
        }
        let last = |stream| {
            redirects
                .iter()
                .rev()
                .find(|(_, _, streams)| streams.contains(&stream))
        };
        if let Some((id, redirect, _)) = last(OUTPUT)
            && !writes_to_process(redirect)
            && beside_pipe(script, stmt, Role::Left) == Some(Token::Or)
        {
            found.add(
                2260,
                mark(script, *id, redirect),
                "the next command of the pipe gets nothing, because the output goes here",
            );
        }
        if let Some((id, redirect, _)) = last(INPUT)
            && !runs_commands(script, *id)
            && beside_pipe(script, stmt, Role::Right).is_some()
        {
            found.add(
                2259,
                mark(script, *id, redirect),
                "what comes through the pipe is lost, because the input is read from here",
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::places;

    #[test]
    fn one_stream_goes_to_one_place() {
        for (text, count) in [
            ("a > b > c", 2),
            ("a 2> b 2>> c", 2),
            ("a < b <<< c", 2),
            ("a &> b > c", 2),
            ("a > b >& c", 2),
            ("a < b > c < d", 2),
            ("{ a; } > b > c > d", 3),
            ("a > b 2> c < d", 0),
            ("a 2>&1 > b > c", 0),
            ("a < b <&3", 0),
            ("a {x}> b {x}> c", 0),
        ] {
            assert_eq!(places(2261, "bash", text).len(), count, "{text}");
        }
    }

    #[test]
    fn a_program_is_no_file() {
        assert_eq!(
            places(2238, "bash", "a > grep; b 2>> rm"),
            ["1:5-1:9", "1:17-1:19"]
        );
        assert_eq!(
            places(
                2238,
                "bash",
                "a > ./rm; a > file; b <<cat\ncat\nc > python <<< ls"
            ),
            [""; 0]
        );
    }

    #[test]
    fn a_pipe_and_a_file_do_not_share_a_stream() {
        for (text, output, input) in [
            ("a > b | c", 1, 0),
            ("a | b > c | d", 1, 0),
            ("a && b > c | d", 1, 0),
            ("a | b < c", 0, 1),
            ("a | b <<< \"$c\"", 0, 1),
            ("a | b < c | d", 0, 1),
            ("a | while b; do c; done < d", 0, 1),
            ("a > b |& c", 0, 0),
            ("a 2> b | c", 0, 0),
            ("a > >(b) | c", 0, 0),
            ("a > b 2>&1 | c", 0, 0),
            ("a | b < <(c)", 0, 0),
            ("a | b <<< \"$(cat)\"", 0, 0),
            ("a | { b < c; }", 0, 0),
            ("a < b | c > d", 0, 0),
        ] {
            assert_eq!(places(2260, "bash", text).len(), output, "{text}");
            assert_eq!(places(2259, "bash", text).len(), input, "{text}");
        }
    }
}
