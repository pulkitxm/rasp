use std::cell::Cell;

use super::{Syntax, nesting};
use crate::generate::Random;

thread_local! {
    static STEPS: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn is_on() -> bool {
    STEPS.get()
}

const PIECES: [&str; 40] = [
    "`", "`", "${", "${", "}", "}", "{", "\\", "$", "<a", "<a>", "<a>", "</a>", "</a>", "<", ">",
    "/>", "/", "<>", "</>", "\"", "'", " b=", "={", "<T>", "<T", "(", ")", "=>", "?", ":", "a",
    " ", "\n", "return ", "//", "/*", "*/", "\u{e9}", ";",
];

#[test]
fn jumping_ahead_sees_what_every_single_byte_shows() {
    let mut deep = 0;
    for seed in 0..60_000 {
        let random = &mut Random::new(seed);
        let text = random.text(&PIECES, 40);
        let syntax = Syntax::Script {
            jsx: random.chance(80),
        };
        let jumped = nesting(&text, syntax);
        STEPS.set(true);
        let stepped = nesting(&text, syntax);
        STEPS.set(false);
        assert_eq!(jumped, stepped, "seed {seed}: {syntax:?} {text:?}");
        deep += usize::from(jumped > 3);
    }
    assert!(deep > 10_000, "{deep}");
}
