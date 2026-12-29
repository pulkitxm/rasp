use std::sync::atomic::{AtomicBool, Ordering};

use memchr::memmem;

use rasp_write::stack;

use crate::fmt::depth::{self, Patterns};

const MAX_NESTING: usize = 20_000;
const MAX_PYTHON_NESTING: usize = 10_000;
const HARMLESS_NESTING: usize = 1000;
const LEVELS_OF_THE_REST: usize = MAX_NESTING - 2 * HARMLESS_NESTING;
const STACK_OF_THE_REST: usize = 48 << 20;
const STACK_OF_A_BRACKET: usize = 2400;
const STACK_OF_AN_OPERATOR: usize = 1100;
const STACK_OF_A_LETTER: usize = 300;
const STACK_OF_A_LETTER_IF_LARGE: usize = 100;
const AT_ONCE: usize = 255;

static REFUSED_UNDER_A_LIMIT: AtomicBool = AtomicBool::new(false);

pub(crate) fn refused_under_a_memory_limit() -> bool {
    REFUSED_UNDER_A_LIMIT.load(Ordering::Relaxed)
}

pub(crate) fn levels_on(levels: usize, stack: usize) -> usize {
    let mebibytes = stack.min(stack::SMALLEST) >> 20;
    (levels * mebibytes) >> (stack::SMALLEST >> 20).trailing_zeros()
}

pub(crate) fn fmt_levels() -> usize {
    levels_on(depth::MAX_NESTING, stack::smallest_in_use())
}

pub(crate) fn fmt_reason() -> String {
    reason(depth::MAX_NESTING, stack::smallest_in_use())
}

pub(crate) fn overflows_the_formatter(script: &[u8], jsx: bool) -> bool {
    let stack = stack::smallest_in_use();
    may_overflow(script) || stack < stack::SMALLEST && is_script_too_deep(script, jsx, stack >> 1)
}

pub(crate) fn script_too_deep(script: &[u8], jsx: bool) -> Option<String> {
    let stack = stack::smallest_in_use();
    is_script_too_deep(script, jsx, stack).then(|| reason(MAX_NESTING, stack))
}

#[cfg(feature = "js")]
pub(crate) fn script_too_deep_to_lint(script: &[u8], jsx: bool) -> Option<String> {
    let stack = stack::smallest_in_use();
    let is_too_long =
        || std::str::from_utf8(script).is_ok_and(|text| depth::is_too_deep_to_lint(text, jsx));
    let is_counted_in_full = stack >= stack::SMALLEST
        && has_bytes_for(script, MAX_NESTING)
        && patterns(script, MAX_NESTING) == Patterns::None;
    if is_counted_in_full {
        let is_too_deep = has_brackets_for(script, stack) || is_too_long();
        return is_too_deep.then(|| reason(MAX_NESTING, stack));
    }
    script_too_deep(script, jsx)
        .or_else(|| is_too_long().then(|| reason(MAX_NESTING, stack::SMALLEST)))
}

fn is_script_too_deep(script: &[u8], jsx: bool, stack: usize) -> bool {
    let most = levels_on(MAX_NESTING, stack);
    has_bytes_for(script, most)
        && (nesting(script, jsx, stack) > most || has_brackets_for(script, stack))
}

fn has_bytes_for(script: &[u8], levels: usize) -> bool {
    script.len() > levels && bytes_between_words(script) >= levels
}

pub(crate) fn bytes_between_words(text: &[u8]) -> usize {
    count(text, |byte| {
        1 - u8::from(byte.is_ascii_digit())
            - u8::from((byte | 0x20).is_ascii_lowercase())
            - u8::from(byte >= 0x80)
    })
}

fn python_could_nest(source: &str, limit: usize) -> bool {
    let words = |word: &str| memmem::find_iter(source.as_bytes(), word).count();
    let signs = |byte| {
        u8::from(matches!(
            byte,
            b'(' | b'[' | b'{' | b'.' | b'-' | b'+' | b'~' | b'\\'
        ))
    };
    let openers = count(source.as_bytes(), signs) + words("not") + words("lambda");
    let indented = source.len().saturating_mul(2).isqrt();
    openers + indented > limit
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
    let stack = stack::smallest_in_use();
    let most = levels_on(MAX_PYTHON_NESTING, stack);
    let too_deep = source.len() > most
        && python_could_nest(source, most)
        && (depth::nesting(source, depth::Syntax::Python) > most
            || may_overflow(source.as_bytes()));
    too_deep.then(|| reason(MAX_PYTHON_NESTING, stack))
}

fn reason(levels: usize, stack: usize) -> String {
    let under = if stack < stack::SMALLEST {
        REFUSED_UNDER_A_LIMIT.store(true, Ordering::Relaxed);
        " under this memory limit"
    } else {
        ""
    };
    format!(
        "nested more than {} levels deep{under}",
        levels_on(levels, stack)
    )
}

fn nesting(script: &[u8], jsx: bool, stack: usize) -> usize {
    let most = levels_on(MAX_NESTING, stack);
    let patterns = patterns(script, most);
    if patterns == Patterns::None {
        let start = script
            .get(..start_of_the_rest(script, stack))
            .unwrap_or(script);
        let (deepest, open) = depth::script(start, jsx, patterns, most);
        if open <= levels_on(HARMLESS_NESTING, stack) {
            return deepest;
        }
    }
    depth::script(script, jsx, patterns, most).0
}

fn patterns(script: &[u8], most: usize) -> Patterns {
    let many = |found: usize| found > most;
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
    let most_stack_left = levels_on(STACK_OF_THE_REST, available);
    let most_levels_left = levels_on(LEVELS_OF_THE_REST, available);
    let letter = if available > stack::SMALLEST {
        STACK_OF_A_LETTER_IF_LARGE
    } else {
        STACK_OF_A_LETTER
    };
    let mut start = script.len();
    let mut stack = 0;
    let mut levels = 0;
    for part in script.rchunks(AT_ONCE) {
        let part_start = start - part.len();
        stack += most_stack(part, letter);
        levels += depth::most_levels(
            script
                .get(part_start.saturating_sub(1)..start)
                .unwrap_or(part),
        );
        if stack > most_stack_left || levels > most_levels_left {
            break;
        }
        start = part_start;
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
