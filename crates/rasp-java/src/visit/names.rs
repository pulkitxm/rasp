/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaseFormat {
    Uppercase,
    Lowercase,
    UpperCamel,
    LowerCamel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Start,
    Type,
    FirstStaticMember,
    Ambiguous,
}

fn case_format(name: &str) -> CaseFormat {
    let letters = || name.chars().filter(|c| c.is_alphabetic());
    let has_uppercase = letters().any(char::is_uppercase);
    if letters().next().is_some_and(char::is_uppercase) {
        if letters().any(char::is_lowercase) || crate::text::width(name) == 1 {
            CaseFormat::UpperCamel
        } else {
            CaseFormat::Uppercase
        }
    } else if has_uppercase {
        CaseFormat::LowerCamel
    } else {
        CaseFormat::Lowercase
    }
}

const fn next(state: State, format: CaseFormat) -> Option<State> {
    match (state, format) {
        (State::Start | State::Type | State::Ambiguous, CaseFormat::UpperCamel) => {
            Some(State::Type)
        }
        (State::Start | State::Ambiguous, CaseFormat::Uppercase) => Some(State::Ambiguous),
        (State::Start, CaseFormat::Lowercase) => Some(State::Start),
        (State::Type, _) => Some(State::FirstStaticMember),
        _ => None,
    }
}

pub(super) fn type_prefix_length(names: &[&str]) -> Option<usize> {
    let mut state = State::Start;
    let mut length = None;
    for (at, name) in names.iter().enumerate() {
        let Some(following) = next(state, case_format(name)) else {
            break;
        };
        state = following;
        if matches!(state, State::Type | State::FirstStaticMember) {
            length = Some(at);
        }
    }
    length
}
