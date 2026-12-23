use memchr::memmem;

use rasp_write::stack;

use crate::fmt::depth::{self, Patterns};

const MAX_NESTING: usize = 20_000;
const MAX_PYTHON_NESTING: usize = 5000;
const HARMLESS_NESTING: usize = 1000;
const STACK_OF_THE_REST: usize = 48 << 20;
const STACK_OF_A_BRACKET: usize = 2400;
const STACK_OF_AN_OPERATOR: usize = 1100;
const STACK_OF_A_LETTER: usize = 100;
const AT_ONCE: usize = 255;

pub(crate) fn script_too_deep(script: &[u8], jsx: bool) -> Option<String> {
    let too_deep = bytes_between_words(script) > MAX_NESTING
        && (nesting(script, jsx) > MAX_NESTING || may_overflow(script));
    too_deep.then(|| reason(MAX_NESTING))
}

fn bytes_between_words(text: &[u8]) -> usize {
    let is_between =
        |byte: u8| !(byte.is_ascii_digit() | (byte | 0x20).is_ascii_lowercase() | (byte >= 0x80));
    text.chunks(AT_ONCE)
        .map(|part| {
            let found = |sum, byte: &u8| sum + u8::from(is_between(*byte));
            usize::from(part.iter().fold(0, found))
        })
        .sum()
}

pub(crate) fn may_overflow(script: &[u8]) -> bool {
    let most = script.len().saturating_mul(STACK_OF_A_BRACKET);
    if most <= stack::SMALLEST || most <= stack::size(0) {
        return false;
    }
    let mut open: usize = 0;
    let mut deepest = 0;
    for byte in script {
        match byte {
            b'(' | b'[' | b'{' => {
                open += 1;
                deepest = deepest.max(open);
            }
            b')' | b']' | b'}' => open = open.saturating_sub(1),
            _ => {}
        }
    }
    deepest > MAX_NESTING
}

pub(crate) fn python_too_deep(source: &str) -> Option<String> {
    let too_deep = bytes_between_words(source.as_bytes()) > MAX_PYTHON_NESTING
        && depth::nesting(source, depth::Syntax::Python) > MAX_PYTHON_NESTING;
    too_deep.then(|| reason(MAX_PYTHON_NESTING))
}

fn reason(levels: usize) -> String {
    format!("nested more than {levels} levels deep")
}

fn nesting(script: &[u8], jsx: bool) -> usize {
    let patterns = patterns(script);
    if patterns == Patterns::None {
        let start = script.get(..start_of_the_rest(script)).unwrap_or(script);
        let (deepest, open) = depth::script(start, jsx, patterns, MAX_NESTING);
        if open <= HARMLESS_NESTING {
            return deepest;
        }
    }
    depth::script(script, jsx, patterns, MAX_NESTING).0
}

fn patterns(script: &[u8]) -> Patterns {
    if script.len() <= MAX_NESTING {
        return Patterns::None;
    }
    let many = |found: usize| found > MAX_NESTING;
    let literals = many(memchr::memchr_iter(b'(', script).count());
    let escaped = |code: &[u8]| memmem::find_iter(script, code).count();
    if memmem::find(script, b"RegExp").is_some()
        && (literals || many(escaped(b"28") + escaped(b"50")))
    {
        Patterns::LiteralsAndStrings
    } else if literals {
        Patterns::Literals
    } else {
        Patterns::None
    }
}

fn start_of_the_rest(script: &[u8]) -> usize {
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
