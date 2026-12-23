use crate::fmt::depth;

const MAX_NESTING: usize = 20_000;
const MAX_PYTHON_NESTING: usize = 10_000;
const HARMLESS_NESTING: usize = 1000;
const STACK_OF_THE_REST: usize = 48 << 20;
const STACK_OF_A_BRACKET: usize = 2400;
const STACK_OF_AN_OPERATOR: usize = 1100;
const STACK_OF_A_LETTER: usize = 100;

pub(crate) fn script_too_deep(script: &[u8], jsx: bool) -> Option<String> {
    (nesting(script, jsx) > MAX_NESTING).then(|| reason(MAX_NESTING))
}

pub(crate) fn python_too_deep(source: &str) -> Option<String> {
    (depth::nesting(source, depth::Syntax::Python) > MAX_PYTHON_NESTING)
        .then(|| reason(MAX_PYTHON_NESTING))
}

fn reason(levels: usize) -> String {
    format!("nested more than {levels} levels deep")
}

fn nesting(script: &[u8], jsx: bool) -> usize {
    let start = script.get(..start_of_the_rest(script)).unwrap_or(script);
    let (deepest, open) = depth::script_with_patterns(start, jsx, MAX_NESTING);
    if open <= HARMLESS_NESTING {
        return deepest;
    }
    depth::script_with_patterns(script, jsx, MAX_NESTING).0
}

fn start_of_the_rest(script: &[u8]) -> usize {
    const AT_ONCE: usize = 255;
    if script.len() * STACK_OF_A_BRACKET <= STACK_OF_THE_REST {
        return 0;
    }
    let mut start = script.len();
    let mut stack = 0;
    for part in script.rchunks(AT_ONCE) {
        stack += most_stack(part);
        if stack > STACK_OF_THE_REST {
            break;
        }
        start -= part.len();
    }
    start
}

fn most_stack(part: &[u8]) -> usize {
    let count = |wanted: fn(u8) -> bool| {
        let found = |sum, byte: &u8| sum + u8::from(wanted(*byte));
        usize::from(part.iter().fold(0, found))
    };
    let brackets = count(|byte| matches!(byte, b'(' | b'[' | b'{' | b'`'));
    let operators = count(|byte| matches!(byte, b'*'..=b'.' | b':'..=b'?' | b'!' | b'~'));
    brackets * STACK_OF_A_BRACKET
        + operators * STACK_OF_AN_OPERATOR
        + part.len() * STACK_OF_A_LETTER
}

#[cfg(test)]
mod tests;
