use super::{Names, is_a_word};
use crate::token::names_a_macro;
use rustc_hash::FxHashSet;
use std::ops::Range;

pub const LITERAL: &str = "\"";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece<'a> {
    Code(&'a str),
    Comment,
    Directive,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bracket {
    Brace(usize),
    Control,
    Attribute,
    Call(usize),
    Other,
}

#[derive(Debug, Default)]
struct Frame {
    places: Vec<usize>,
    conditions: usize,
    last: Option<usize>,
    is_ended: bool,
}

#[derive(Debug, Default)]
pub struct Statements {
    frame_of: Vec<usize>,
    frames: Vec<Frame>,
    directives: Vec<usize>,
    places: Vec<usize>,
    continued: Vec<(usize, usize)>,
}

fn holds(places: &[usize], range: &Range<usize>) -> bool {
    places
        .get(places.partition_point(|&place| place < range.start))
        .is_some_and(|&place| place < range.end)
}

fn is_a_keyword(code: &str) -> bool {
    matches!(
        code,
        "if" | "for"
            | "while"
            | "switch"
            | "return"
            | "co_return"
            | "co_yield"
            | "co_await"
            | "throw"
            | "delete"
            | "new"
            | "sizeof"
            | "alignof"
            | "decltype"
            | "typeof"
            | "__typeof"
            | "__typeof__"
            | "typeof_unqual"
            | "_Atomic"
            | "_BitInt"
            | "asm"
            | "_asm"
            | "__asm"
            | "__asm__"
            | "__extension__"
            | "case"
            | "goto"
            | "operator"
            | "constexpr"
            | "static_assert"
            | "_Static_assert"
            | "requires"
            | "catch"
            | "__except"
            | "not"
            | "compl"
    )
}

fn is_an_attribute(code: &str) -> bool {
    matches!(
        code,
        "__attribute__" | "__attribute" | "__declspec" | "alignas" | "_Alignas"
    )
}

fn sounds_like_a_branch(name: &str) -> bool {
    names_a_macro(name)
        && ["ELSE", "ELIF", "CATCH", "EXCEPT", "FINALLY"]
            .iter()
            .any(|word| name.contains(word))
}

fn goes_on(code: &str) -> bool {
    matches!(
        code,
        "and" | "or" | "xor" | "bitand" | "bitor" | "not_eq" | "and_eq" | "or_eq" | "xor_eq"
    ) || !(code == LITERAL
        || is_a_word(code)
        || code.starts_with(|c: char| c.is_ascii_digit())
        || matches!(code, "{" | "}" | "@" | "~" | "!" | "#" | "++" | "--" | "::"))
}

struct Reader<'n, 'a> {
    names: &'n Names<'a>,
    loops: &'n FxHashSet<&'n str>,
    brackets: Vec<Bracket>,
    frame: usize,
    starts: bool,
    macro_at: Option<usize>,
    name_at: Option<usize>,
    call_at: Option<usize>,
    ended_call: Option<usize>,
    is_attribute: bool,
    before: [&'a str; 2],
    last: usize,
    ended: Option<usize>,
    saw_do: bool,
    is_stepped: bool,
    found: Statements,
}

impl<'a> Reader<'_, 'a> {
    fn note(&mut self, at: usize) {
        self.found.places.push(at);
        if let Some(frame) = self.found.frames.get_mut(self.frame) {
            frame.places.push(at);
        }
    }

    fn is_in_a_block(&self) -> bool {
        matches!(self.brackets.last(), None | Some(Bracket::Brace(_)))
    }

    fn enter(&mut self) {
        self.brackets.push(Bracket::Brace(self.frame));
        self.frame = self.found.frames.len();
        self.found.frames.push(Frame::default());
        self.starts = true;
    }

    fn leave(&mut self) {
        let unended = self
            .found
            .frames
            .get(self.frame)
            .filter(|frame| !frame.is_ended)
            .and_then(|frame| frame.last);
        if let Some(last) = unended {
            self.note(last);
        }
        let outer =
            self.brackets
                .iter()
                .enumerate()
                .rev()
                .find_map(|(at, bracket)| match bracket {
                    Bracket::Brace(frame) => Some((at, *frame)),
                    _ => None,
                });
        if let Some((at, frame)) = outer {
            self.brackets.truncate(at);
            self.frame = frame;
        }
        self.starts = true;
    }

    fn open(&mut self, call: Option<usize>, is_attribute: bool) {
        let [before, earlier] = self.before;
        let is_control = matches!(before, "if" | "for" | "while" | "switch")
            || is_a_word(before) && matches!(earlier, "if" | "for" | "while")
            || self.loops.contains(before);
        self.brackets.push(if is_control {
            Bracket::Control
        } else if is_attribute {
            Bracket::Attribute
        } else {
            call.map_or(Bracket::Other, Bracket::Call)
        });
    }

    fn close(&mut self) {
        if self.is_in_a_block() {
            return;
        }
        match self.brackets.pop() {
            Some(Bracket::Control | Bracket::Attribute) => self.starts = true,
            Some(Bracket::Call(name)) => self.ended_call = Some(name),
            _ => {}
        }
    }

    fn colon(&mut self) {
        if !self.is_in_a_block() {
            return;
        }
        if let Some(frame) = self.found.frames.get_mut(self.frame) {
            self.starts = frame.conditions == 0;
            frame.conditions = frame.conditions.saturating_sub(1);
        }
    }

    fn word(&mut self, at: usize, code: &'a str) {
        if matches!(code, "else" | "do" | "try") {
            self.starts = self.is_in_a_block();
        } else if is_an_attribute(code) {
            self.is_attribute = true;
        } else if !is_a_keyword(code) && !self.loops.contains(code) {
            if self.names.defined.contains(code) || names_a_macro(code) {
                self.macro_at = Some(at);
            } else {
                self.call_at = Some(at);
            }
        }
    }

    fn inner_word(&mut self, at: usize, code: &'a str) {
        if is_an_attribute(code) || is_a_keyword(code) || code == "else" {
            return;
        }
        self.call_at = Some(at);
        if self.names.defined.contains(code) || names_a_macro(code) {
            self.name_at = Some(at);
        }
    }

    fn pass(&mut self, at: usize, code: &'a str) {
        self.last = at;
        if code != "{"
            && let Some(frame) = self.found.frames.get_mut(self.frame)
        {
            frame.last = Some(at);
            frame.is_ended = matches!(code, ";" | "}" | ":");
        }
        self.before = [code, self.before[0]];
    }

    fn read(&mut self, at: usize, code: &'a str) {
        let is_pending =
            self.macro_at.is_some() || self.name_at.is_some() || self.ended_call.is_some();
        if is_pending && matches!(code, "++" | "--") {
            self.is_stepped = true;
            self.pass(at, code);
            return;
        }
        let is_stepped = std::mem::take(&mut self.is_stepped);
        let goes_on =
            |code: &str| goes_on(code) && !(is_stepped && matches!(code, "*" | "&" | "(" | "::"));
        let name = self
            .macro_at
            .take()
            .filter(|_| matches!(code, "(" | ";") || !goes_on(code));
        let call = self.ended_call.take().filter(|_| !goes_on(code));
        let inner = self.name_at.take().filter(|_| !goes_on(code));
        for place in [name, call, inner].into_iter().flatten() {
            self.note(place);
        }
        if self.names.open.contains(code) {
            self.note(at);
        }
        self.saw_do |= code == "do";
        let continues = self.names.taking_a_block.contains(code)
            || self.saw_do && self.names.ending_a_loop.contains(code)
            || sounds_like_a_branch(code) && !self.names.defined.contains(code);
        if continues {
            self.found.continued.push((self.last, at));
        }
        if code == "else"
            && !matches!(self.before[0], ";" | "}")
            && let Some(ended) = self.ended
        {
            self.found.continued.push((ended, at));
        }
        if matches!(code, "if" | "for" | "while" | "switch" | "do" | "else")
            || self.loops.contains(code)
        {
            self.ended = None;
        } else if matches!(code, ";" | "}") {
            self.ended = Some(at);
        }
        let was_start = std::mem::take(&mut self.starts);
        let call_at = self.call_at.take();
        let is_attribute = std::mem::take(&mut self.is_attribute);
        match code {
            "{" => self.enter(),
            "}" => self.leave(),
            "(" => self.open(call_at, is_attribute),
            "[" => self.brackets.push(if was_start {
                Bracket::Attribute
            } else {
                Bracket::Other
            }),
            ")" | "]" => self.close(),
            ";" if self.is_in_a_block() => {
                self.starts = true;
                if let Some(frame) = self.found.frames.get_mut(self.frame) {
                    frame.conditions = 0;
                }
            }
            ";" if self.brackets.last() != Some(&Bracket::Control) => self.note(at),
            "?" => {
                if let Some(frame) = self.found.frames.get_mut(self.frame) {
                    frame.conditions += 1;
                }
            }
            ":" => self.colon(),
            _ if was_start && is_a_word(code) => self.word(at, code),
            _ if is_a_word(code) && self.is_in_a_block() => self.inner_word(at, code),
            _ => {}
        }
        self.pass(at, code);
    }
}

impl Statements {
    pub fn read<'a>(
        pieces: impl Iterator<Item = Piece<'a>>,
        names: &Names<'a>,
        loops: &FxHashSet<&str>,
    ) -> Self {
        let mut reader = Reader {
            names,
            loops,
            brackets: Vec::new(),
            frame: 0,
            starts: true,
            macro_at: None,
            name_at: None,
            call_at: None,
            ended_call: None,
            is_attribute: false,
            before: [""; 2],
            last: 0,
            ended: None,
            saw_do: false,
            is_stepped: false,
            found: Self {
                frames: vec![Frame::default()],
                ..Self::default()
            },
        };
        for (at, piece) in pieces.enumerate() {
            let outer = reader.frame;
            match piece {
                Piece::Code(code) => reader.read(at, code),
                Piece::Directive => reader.found.directives.push(at),
                Piece::Comment => {}
            }
            reader.found.frame_of.push(outer.min(reader.frame));
        }
        let ended = [reader.macro_at.take(), reader.ended_call.take()];
        for place in ended.into_iter().flatten() {
            reader.note(place);
        }
        let mut found = reader.found;
        found.places.sort_unstable();
        for frame in &mut found.frames {
            frame.places.sort_unstable();
        }
        found
    }

    fn is_continued(&self, range: &Range<usize>) -> bool {
        let after = self
            .continued
            .partition_point(|&(last, _)| last < range.end);
        after
            .checked_sub(1)
            .and_then(|at| self.continued.get(at))
            .is_some_and(|&(last, next)| last >= range.start && next >= range.end)
    }

    pub fn hold_a_directive(&self, range: &Range<usize>) -> bool {
        holds(&self.directives, range)
    }

    pub fn may_be_several(&self, range: &Range<usize>) -> bool {
        if self.is_continued(range) {
            return true;
        }
        if holds(&self.directives, range) {
            return holds(&self.places, range);
        }
        self.frame_of
            .get(range.start)
            .and_then(|&frame| self.frames.get(frame))
            .is_some_and(|frame| holds(&frame.places, range))
    }
}
