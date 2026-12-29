use crate::construct::partial_space_or_tab::space_or_tab;
use crate::state::{Name as StateName, State};
use crate::tokenizer::Tokenizer;

pub fn start(tokenizer: &mut Tokenizer) -> State {
    if matches!(tokenizer.current, Some(b'\t' | b' ')) {
        tokenizer.attempt(State::Next(StateName::BlankLineAfter), State::Nok);
        State::Retry(space_or_tab(tokenizer))
    } else {
        State::Retry(StateName::BlankLineAfter)
    }
}

pub fn after(tokenizer: &mut Tokenizer) -> State {
    match tokenizer.current {
        None | Some(b'\n') => State::Ok,
        _ => State::Nok,
    }
}

pub fn is_ahead(tokenizer: &mut Tokenizer) -> bool {
    let bytes = tokenizer.parse_state.bytes;
    let index = tokenizer.point.index;
    let (start, mut end) = tokenizer.tokenize_state.whitespace_ahead;

    if index < start || index >= end {
        end = index;
        while matches!(bytes.get(end), Some(b'\t' | b' ')) {
            end += 1;
        }
        tokenizer.tokenize_state.whitespace_ahead = (index, end);
    }

    matches!(bytes.get(end), None | Some(b'\n' | b'\r'))
}
