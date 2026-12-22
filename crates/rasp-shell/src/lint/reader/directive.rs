use super::super::directive::Disable;
use super::super::shell::Shell;
use super::{Fail, Reader, Res, is_space};

type Mark = (u16, u16);

#[derive(Default)]
pub(super) struct Marks {
    found: bool,
    codes: Vec<Mark>,
    source: Option<String>,
}

fn code(text: &str) -> Option<u16> {
    let digits = text.strip_prefix("SC").unwrap_or(text);
    (!digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit()))
        .then(|| digits.parse().unwrap_or(u16::MAX))
}

fn range(text: &str) -> Option<Mark> {
    if text == "all" {
        return Some((0, u16::MAX));
    }
    match text.split_once('-') {
        Some((from, to)) => Some((code(from)?, code(to)?.checked_sub(1)?)),
        None => code(text).map(|code| (code, code)),
    }
}

impl Reader {
    pub(super) fn directive_body(&self) -> Option<usize> {
        if self.peek() != Some('#') {
            return None;
        }
        let spaces = self
            .rest()
            .iter()
            .skip(1)
            .take_while(|c| is_space(**c))
            .count();
        let mut rest = self.rest().iter().skip(1 + spaces);
        ("shellcheck".chars().all(|c| rest.next() == Some(&c))).then_some(self.at + spaces + 11)
    }

    pub(super) fn sees_directive(&self) -> bool {
        self.directive_body().is_some()
    }

    pub(super) fn misplaced_directive(&mut self, nested: bool) -> Fail {
        let start = self.at;
        self.note_at(1126, start);
        let fail = |reader: &mut Self| {
            let read = reader.directive(&mut Marks::default(), false);
            read.err().unwrap_or_else(|| reader.fail())
        };
        if nested {
            let fail = self.within(start, |reader| Err::<(), _>(fail(reader)));
            return fail.err().unwrap_or_else(|| self.fail());
        }
        fail(self)
    }

    pub(super) fn file_directives(&mut self) -> Res<()> {
        let mut marks = Marks::default();
        while self.sees_directive() {
            let start = self.at;
            self.within(start, |reader| reader.directive(&mut marks, true))?;
            self.all_space()?;
        }
        self.sources.extend(marks.source);
        for (from, to) in marks.codes {
            self.directives.disabled.push(Disable {
                start: 0,
                stop: usize::MAX,
                from,
                to,
            });
        }
        Ok(())
    }

    pub(super) fn directives(&mut self) -> Res<Marks> {
        let mut marks = Marks::default();
        while self.sees_directive() {
            let start = self.at;
            self.within(start, |reader| reader.directive(&mut marks, false))?;
            marks.found = true;
            self.all_space()?;
        }
        Ok(marks)
    }

    pub(super) fn covered(
        &mut self,
        marks: Marks,
        read: impl FnOnce(&mut Self) -> Res<()>,
    ) -> Res<()> {
        let start = self.at;
        if marks.found {
            self.directives.annotated.push(self.offset(start));
        }
        let sources = self.sources.len();
        self.sources.extend(marks.source);
        let read = read(self);
        self.sources.truncate(sources);
        let (start, stop) = (self.offset(start), self.offset(self.at));
        for (from, to) in marks.codes {
            self.directives.disabled.push(Disable {
                start,
                stop,
                from,
                to,
            });
        }
        read
    }

    fn directive(&mut self, marks: &mut Marks, whole_file: bool) -> Res<()> {
        if let Some(body) = self.directive_body() {
            self.at = body;
        }
        if self.eat_while(is_space) == 0 {
            return Err(self.fail());
        }
        loop {
            self.directive_key(marks, whole_file)?;
            _ = self.space();
            match self.peek() {
                None | Some('\n' | '\r') => return Ok(()),
                Some('#') => break,
                Some(c) if c.is_ascii_alphabetic() || c == '-' => {}
                Some(_) => {
                    self.note_at(1125, self.at);
                    break;
                }
            }
        }
        self.rest_of_line();
        Ok(())
    }

    fn directive_key(&mut self, marks: &mut Marks, whole_file: bool) -> Res<()> {
        let start = self.at;
        let length = self.eat_while(|c| c.is_ascii_alphabetic() || c == '-');
        if length == 0 || self.peek() != Some('=') {
            return Err(self.fail());
        }
        let key: String = self.slice(start, self.at).iter().collect();
        self.at += 1;
        match key.as_str() {
            "disable" => self.disabled_codes(marks),
            "enable" => {
                let value = self.setting(false);
                self.directives
                    .enabled
                    .extend(value.split(',').map(str::to_owned));
                Ok(())
            }
            "shell" | "source" | "source-path" => self.named_setting(&key, marks, whole_file),
            "external-sources" | "extended-analysis" => {
                self.switch(&key);
                Ok(())
            }
            _ => {
                self.note_at(1107, start);
                drop(self.setting(false));
                Ok(())
            }
        }
    }

    fn setting(&mut self, returns: bool) -> String {
        if let Some(quote @ ('"' | '\'')) = self.peek() {
            let start = self.at + 1;
            let length = self
                .rest()
                .iter()
                .skip(1)
                .take_while(|c| **c != quote && **c != '\n')
                .count();
            if self.char_at(start + length) == Some(quote) {
                self.at = start + length + 1;
                return self.slice(start, start + length).iter().collect();
            }
        }
        let start = self.at;
        _ = self.eat_while(|c| !matches!(c, ' ' | '\t' | '\n') && (returns || c != '\r'));
        self.slice(start, self.at).iter().collect()
    }

    fn named_setting(&mut self, key: &str, marks: &mut Marks, whole_file: bool) -> Res<()> {
        let start = self.at;
        let value = self.setting(true);
        if value.is_empty() {
            return Err(self.fail());
        }
        match key {
            "shell" => {
                let shell = Shell::from_name(&value);
                if shell.is_none() {
                    self.note_at(1103, start);
                }
                if whole_file && self.directives.shell.is_none() {
                    self.directives.shell = Some(shell.unwrap_or(Shell::Bash));
                }
            }
            "source" => _ = marks.source.get_or_insert(value),
            _ => {}
        }
        Ok(())
    }

    fn switch(&mut self, key: &str) {
        let start = self.at;
        let value = self.setting(false);
        let external = key == "external-sources";
        if !matches!(value.as_str(), "true" | "false") {
            self.note_at(if external { 1145 } else { 1146 }, start);
        } else if external && value == "true" {
            self.note_at(1144, start);
        }
    }

    fn disabled_codes(&mut self, marks: &mut Marks) -> Res<()> {
        let quote = self.peek().filter(|c| matches!(c, '"' | '\''));
        if quote.is_some() {
            self.at += 1;
        }
        let mut first = true;
        loop {
            let start = self.at;
            _ = self.eat_while(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            let text: String = self.slice(start, self.at).iter().collect();
            if text.is_empty() && first {
                break;
            }
            let Some(mark) = range(&text) else {
                _ = self.eat_while(|c| c.is_ascii_alphanumeric() || c == ',');
                return Err(self.fail());
            };
            marks.codes.push(mark);
            first = false;
            if !self.eat(",") {
                break;
            }
        }
        if let Some(quote) = quote
            && !self.eat(quote.encode_utf8(&mut [0; 4]))
        {
            return Err(self.fail());
        }
        Ok(())
    }
}
