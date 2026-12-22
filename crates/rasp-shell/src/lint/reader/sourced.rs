use super::word::Word;
use super::{Reader, Wanted, is_name};

enum Target {
    Named(String),
    Joined(String),
    Unknown,
}

pub(super) enum Sourcing {
    Off,
    Start,
    Path,
    Next,
}

#[derive(Default)]
struct Path {
    text: String,
    head: bool,
    started: bool,
}

impl Path {
    const fn expansion(&mut self) -> bool {
        let fits = !self.started && !self.head;
        self.head = true;
        fits
    }

    fn push(&mut self, c: char) {
        self.started = true;
        self.text.push(c);
    }
}

impl Reader {
    pub(super) fn sourcing(&mut self, state: &Sourcing, word: Word) -> Sourcing {
        if matches!(state, Sourcing::Off) {
            return Sourcing::Off;
        }
        let target = self.target(word);
        match (state, &target) {
            (Sourcing::Start, Target::Named(text)) if text == "--" => Sourcing::Next,
            (Sourcing::Start, Target::Named(text)) if text == "-p" => Sourcing::Path,
            (Sourcing::Path, _) => Sourcing::Next,
            _ => {
                self.unread(word, target);
                Sourcing::Off
            }
        }
    }

    pub(super) fn sourced_nothing(&mut self, state: &Sourcing, name: Word) {
        if !matches!(state, Sourcing::Off) {
            self.unread(name, Target::Unknown);
        }
    }

    fn unread(&mut self, word: Word, target: Target) {
        let target = self
            .sources
            .last()
            .map_or(target, |source| Target::Named(source.clone()));
        let path = match target {
            Target::Named(text) if text == "/dev/null" => {
                let start = self.offset(word.start);
                self.directives.resolved.push(start);
                return;
            }
            Target::Named(text) if text.starts_with("~/") => None,
            Target::Named(text) | Target::Joined(text) => Some(text),
            Target::Unknown => None,
        };
        let code = if path.is_some() { 1091 } else { 1090 };
        if let Some(path) = path {
            let folders = self.folders.clone();
            let start = self.offset(word.start);
            _ = self.wanted.entry(start).or_insert(Wanted { path, folders });
        }
        self.note(code, word.start, word.stop);
    }

    fn target(&self, word: Word) -> Target {
        let mut path = Path::default();
        let mut quoted = false;
        let mut at = word.start;
        while at < word.stop {
            let Some(c) = self.char_at(at) else {
                break;
            };
            let next = self.char_at(at + 1);
            match c {
                '"' => quoted = !quoted,
                '$' if !quoted && next == Some('"') => path.started = true,
                '$' if next == Some('[') => return Target::Unknown,
                '\'' if !quoted => at = self.literal_text(at + 1, false, &mut path),
                '$' if !quoted && next == Some('\'') => {
                    at = self.literal_text(at + 2, true, &mut path);
                }
                '$' | '`' => {
                    let stop = self.expansion_end(at);
                    if stop <= at + 1 {
                        path.push(c);
                    } else if !path.expansion() {
                        return Target::Unknown;
                    } else {
                        at = stop - 1;
                    }
                }
                '\\' => {
                    at += 1;
                    let special = matches!(next, Some('$' | '`' | '"' | '\\' | '\n'));
                    if quoted && !special {
                        path.push(c);
                    }
                    if let Some(next) = next.filter(|next| *next != '\n') {
                        path.push(next);
                    }
                }
                _ if !quoted && self.expands(at, c, word.stop) => return Target::Unknown,
                _ => path.push(c),
            }
            at += 1;
        }
        if !path.head {
            Target::Named(path.text)
        } else if path.text.starts_with('/') {
            Target::Joined(path.text.trim_start_matches('/').to_owned())
        } else {
            Target::Unknown
        }
    }

    fn literal_text(&self, from: usize, escapes: bool, path: &mut Path) -> usize {
        let mut at = from;
        path.started = true;
        while let Some(c) = self.char_at(at) {
            if c == '\'' {
                break;
            }
            path.push(c);
            if escapes && c == '\\' {
                at += 1;
                path.text.extend(self.char_at(at));
            }
            at += 1;
        }
        at
    }

    fn expands(&self, at: usize, c: char, stop: usize) -> bool {
        match c {
            '*' | '?' | '<' | '>' => true,
            '+' | '@' | '!' => self.char_at(at + 1) == Some('('),
            '[' => self.matches_one(at + 1, stop),
            '{' => {
                self.char_at(at + 1) != Some('}') && !self.literal_braces.contains(&self.offset(at))
            }
            _ => false,
        }
    }

    fn matches_one(&self, from: usize, stop: usize) -> bool {
        let negated = matches!(self.char_at(from), Some('!' | '^'));
        let first = from + usize::from(negated);
        self.slice(first, stop)
            .iter()
            .enumerate()
            .take_while(|(_, c)| !matches!(c, '\'' | '"' | '{'))
            .find(|(at, c)| *at > 0 && **c == ']')
            .is_some_and(|(at, _)| self.char_at(first + at - 1) != Some('$'))
    }

    fn expansion_end(&self, at: usize) -> usize {
        let simple = self
            .char_at(at + 1)
            .filter(|_| self.char_at(at) == Some('$'));
        match simple {
            Some('{' | '(' | '[') | None => self
                .expansions
                .get(&self.offset(at))
                .map_or(at + 1, |stop| {
                    self.text.offsets.partition_point(|offset| offset < stop)
                }),
            Some(c) if is_name(c) && !c.is_ascii_digit() => {
                at + 1
                    + self
                        .slice(at + 1, self.end_at())
                        .iter()
                        .take_while(|c| is_name(**c))
                        .count()
            }
            Some(c) if c.is_ascii_digit() || "@*#?-$!".contains(c) => at + 2,
            Some(_) => at + 1,
        }
    }
}
