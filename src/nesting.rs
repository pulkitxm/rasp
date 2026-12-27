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

fn is_script_too_deep(script: &[u8], jsx: bool, stack: usize) -> bool {
    let most = levels_on(MAX_NESTING, stack);
    script.len() > most
        && bytes_between_words(script) > most
        && (nesting(script, jsx, stack) > most || has_brackets_for(script, stack))
}

fn bytes_between_words(text: &[u8]) -> usize {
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
        levels += most_levels(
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

fn levels_at(before: u8, byte: u8) -> u8 {
    let is = |sign: u8| u8::from(byte == sign);
    let starts = |first: u8, second: u8| u8::from(before == first) & u8::from(byte == second);
    let brackets = is(b'(') + is(b'[');
    let signs = is(b'{') + is(b'`') + is(b'?') + is(b'=') + is(b'.') + is(b'<');
    let operators = is(b'+') + is(b'-') + is(b'!') + is(b'~') + is(b':');
    let keywords = starts(b't', b'y')
        + starts(b'v', b'o')
        + starts(b'd', b'e')
        + starts(b'a', b'w')
        + starts(b'n', b'e')
        + starts(b'y', b'i')
        + starts(b'd', b'o');
    2 * brackets + signs + operators + keywords
}

fn most_levels(bytes: &[u8]) -> usize {
    let Some((first, after)) = bytes.split_first() else {
        return 0;
    };
    let (before, _) = bytes.split_at(after.len());
    let (chunks, rest) = after.as_chunks::<64>();
    let (chunks_before, rest_before) = before.as_chunks::<64>();
    let whole: usize = chunks_before
        .iter()
        .zip(chunks)
        .map(|(before, chunk)| {
            let pairs = before.iter().zip(chunk);
            usize::from(pairs.fold(0_u8, |all, (a, b)| all + levels_at(*a, *b)))
        })
        .sum();
    let left = rest_before.iter().zip(rest);
    let left: usize = left.map(|(a, b)| usize::from(levels_at(*a, *b))).sum();
    usize::from(levels_at(0, *first)) + whole + left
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
