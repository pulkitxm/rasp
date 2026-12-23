use memchr::memmem;

use rasp_write::stack;

use crate::fmt::depth::{self, Patterns};

const MAX_NESTING: usize = 20_000;
const MAX_PYTHON_NESTING: usize = 10_000;
const HARMLESS_NESTING: usize = 1000;
const STACK_OF_THE_REST: usize = 48 << 20;
const STACK_OF_A_BRACKET: usize = 2400;
const STACK_OF_AN_OPERATOR: usize = 1100;
const STACK_OF_A_LETTER: usize = 300;
const STACK_OF_A_LETTER_IF_LARGE: usize = 100;
const AT_ONCE: usize = 255;

pub(crate) fn script_too_deep(script: &[u8], jsx: bool) -> Option<String> {
    is_script_too_deep(script, jsx, stack::smallest_in_use()).then(|| reason(MAX_NESTING))
}

fn is_script_too_deep(script: &[u8], jsx: bool, stack: usize) -> bool {
    script.len() > MAX_NESTING
        && bytes_between_words(script) > MAX_NESTING
        && (nesting(script, jsx, stack) > MAX_NESTING || has_brackets_for(script, stack))
}

fn bytes_between_words(text: &[u8]) -> usize {
    count(text, |byte| {
        1 - u8::from(byte.is_ascii_digit())
            - u8::from((byte | 0x20).is_ascii_lowercase())
            - u8::from(byte >= 0x80)
    })
}

fn python_could_nest(source: &str, limit: usize) -> bool {
    let word = |word: &str| memmem::find_iter(source.as_bytes(), word).count();
    let signs = |byte| {
        u8::from(matches!(
            byte,
            b'(' | b'[' | b'{' | b'.' | b'-' | b'+' | b'~'
        ))
    };
    let openers = count(source.as_bytes(), signs) + word("not") + word("lambda");
    let indented = source.len().saturating_mul(2).isqrt();
    2 * openers + indented > limit && openers + calls_of_results(source) + indented > limit
}

fn calls_of_results(source: &str) -> usize {
    let bytes = source.as_bytes().iter();
    bytes
        .clone()
        .zip(bytes.skip(1))
        .filter(|(before, byte)| {
            matches!(before, b')' | b']') && matches!(byte, b'(' | b'[' | b'{')
        })
        .count()
}

fn count(text: &[u8], counted: impl Fn(u8) -> u8) -> usize {
    text.chunks(AT_ONCE)
        .map(|part| usize::from(part.iter().fold(0, |sum, byte| sum + counted(*byte))))
        .sum()
}

pub(crate) fn may_overflow(text: &[u8]) -> bool {
    has_brackets_for(text, stack::smallest_in_use())
}

fn has_brackets_for(text: &[u8], stack: usize) -> bool {
    let fills = |brackets: usize| brackets.saturating_mul(STACK_OF_A_BRACKET) > stack;
    if !fills(text.len()) {
        return false;
    }
    let mut open: usize = 0;
    let mut deepest = 0;
    for byte in text {
        match byte {
            b'(' | b'[' | b'{' => {
                open += 1;
                deepest = deepest.max(open);
            }
            b')' | b']' | b'}' => open = open.saturating_sub(1),
            _ => {}
        }
    }
    fills(deepest)
}

pub(crate) fn python_too_deep(source: &str) -> Option<String> {
    let too_deep = source.len() > MAX_PYTHON_NESTING
        && python_could_nest(source, MAX_PYTHON_NESTING)
        && (depth::nesting(source, depth::Syntax::Python) > MAX_PYTHON_NESTING
            || may_overflow(source.as_bytes()));
    too_deep.then(|| reason(MAX_PYTHON_NESTING))
}

fn reason(levels: usize) -> String {
    format!("nested more than {levels} levels deep")
}

fn nesting(script: &[u8], jsx: bool, stack: usize) -> usize {
    let patterns = patterns(script);
    if patterns == Patterns::None {
        let start = script
            .get(..start_of_the_rest(script, stack))
            .unwrap_or(script);
        let (deepest, open) = depth::script(start, jsx, patterns, MAX_NESTING);
        if open <= HARMLESS_NESTING {
            return deepest;
        }
    }
    depth::script(script, jsx, patterns, MAX_NESTING).0
}

fn patterns(script: &[u8]) -> Patterns {
    let many = |found: usize| found > MAX_NESTING;
    let literal = memchr::memchr_iter(b'(', script).count();
    let literals = many(literal);
    let escaped = |code: &[u8]| memmem::find_iter(script, code).count();
    if memmem::find(script, b"RegExp").is_some() && many(literal + escaped(b"28") + escaped(b"50"))
    {
        Patterns::LiteralsAndStrings
    } else if literals {
        Patterns::Literals
    } else {
        Patterns::None
    }
}

fn start_of_the_rest(script: &[u8], available: usize) -> usize {
    if script.len().saturating_mul(STACK_OF_A_BRACKET) <= STACK_OF_THE_REST {
        return 0;
    }
    let letter = if available > stack::SMALLEST {
        STACK_OF_A_LETTER_IF_LARGE
    } else {
        STACK_OF_A_LETTER
    };
    let mut start = script.len();
    let mut stack = 0;
    for part in script.rchunks(AT_ONCE) {
        stack += most_stack(part, letter);
        if stack > STACK_OF_THE_REST {
            break;
        }
        start -= part.len();
    }
    start
}

fn most_stack(part: &[u8], letter: usize) -> usize {
    let count = |wanted: fn(u8) -> bool| {
        let found = |sum, byte: &u8| sum + u8::from(wanted(*byte));
        usize::from(part.iter().fold(0, found))
    };
    let brackets = count(|byte| matches!(byte, b'(' | b'[' | b'{' | b'`'));
    let operators = count(|byte| matches!(byte, b'*'..=b'.' | b':'..=b'?' | b'!' | b'~'));
    brackets * STACK_OF_A_BRACKET + operators * STACK_OF_AN_OPERATOR + part.len() * letter
}

#[cfg(test)]
mod tests;
