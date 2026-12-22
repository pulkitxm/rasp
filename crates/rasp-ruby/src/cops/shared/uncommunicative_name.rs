use crate::ast::{Child, Node};
use crate::cop::Cx;
use crate::cops::shared::sexp::to_sexp;
use crate::kind::Kind;
use crate::source::RubyStr;
use crate::util::signed;

fn full_name(argument: Node<'_>) -> Option<String> {
    match argument.child(0) {
        Child::Sym(name) => Some(name.to_owned()),
        Child::Node(node) => Some(to_sexp(node, 0)),
        _ => None,
    }
}

pub fn check_names<'a>(cx: &Cx<'a>, arguments: &[Node<'a>], kind: &str) {
    let allowed = cx.config.strings("AllowedNames");
    let forbidden = cx.config.strings("ForbiddenNames");
    let Some(min) = cx.config.int("MinNameLength") else {
        cx.abort();
        return;
    };
    for argument in arguments {
        let Some(full_name) = full_name(*argument).filter(|name| name != "_") else {
            continue;
        };
        let name = full_name.trim_start_matches('_');
        if allowed.iter().any(|allowed| allowed == name) {
            continue;
        }
        let sigil = match argument.kind() {
            Kind::Restarg => 1,
            Kind::Kwrestarg => 2,
            _ => 0,
        };
        let begin = argument.begin_pos();
        let range = cx.range(begin, begin + full_name.char_len() + sigil);
        if forbidden.iter().any(|forbidden| forbidden == name) {
            cx.offense(range, format!("Do not use {name} as a name for a {kind}."));
        }
        if name.contains(char::is_uppercase) {
            cx.offense(range, format!("Only use lowercase characters for {kind}."));
        }
        if signed(name.char_len()) < min {
            let label = format!("{}{}", kind[..1].to_uppercase(), &kind[1..]);
            cx.offense(
                range,
                format!("{label} must be at least {min} characters long."),
            );
        }
        if !cx.config.truthy("AllowNamesEndingInNumbers")
            && name.ends_with(|c: char| c.is_ascii_digit())
        {
            cx.offense(range, format!("Do not end {kind} with a number."));
        }
    }
}
