use super::super::directive::{Analysis, Disable};
use super::super::shell::Shell;
use super::{Fail, Reader, Res, is_space, is_wide_space};

type Mark = (u16, u16);

#[derive(Default)]
pub(super) struct Marks {
    found: bool,
    codes: Vec<Mark>,
    source: Option<String>,
    folders: Vec<String>,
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
        if self.config || self.peek() != Some('#') {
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
        let glued = self.directive_body().and_then(|at| self.char_at(at));
        if glued.is_some_and(|c| !is_space(c)) {
            self.rest_of_line();
        }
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
            let counts = start >= self.late_shebang;
            let mut without_effect = Marks::default();
            let marks = if counts {
                &mut marks
            } else {
                &mut without_effect
            };
            self.within(start, |reader| reader.directive(marks, counts))?;
            self.all_space()?;
        }
        self.sources.extend(marks.source);
        self.folders.extend(marks.folders);
        self.disable_everywhere(marks.codes);
        Ok(())
    }

    pub(super) fn config(&mut self) -> Res<(Option<String>, Vec<String>)> {
        let mut marks = Marks::default();
        self.config_space()?;
        while !self.done() {
            self.settings(&mut marks, true)?;
            self.config_space()?;
        }
        self.disable_everywhere(marks.codes);
        Ok((marks.source, marks.folders))
    }

    fn config_space(&mut self) -> Res<()> {
        loop {
            self.flat_space();
            let continued = self.eat("\\\n");
            if self.peek() == Some('#') {
                let start = self.at;
                self.rest_of_line();
                if self.done() && self.at > start + 1 {
                    return Err(self.fail());
                }
            }
            if self.peek() == Some('\r') {
                self.note_at(1017, self.at);
                self.at += 1;
                if self.peek() != Some('\n') {
                    return Err(self.fail());
                }
            }
            if !self.eat("\n") {
                let odd = continued && !self.done();
                return if odd { Err(self.fail()) } else { Ok(()) };
            }
        }
    }

    fn disable_everywhere(&mut self, codes: Vec<Mark>) {
        let everywhere = codes.into_iter().map(|(from, to)| Disable {
            start: 0,
            stop: usize::MAX,
            from,
            to,
        });
        self.directives.disabled.extend(everywhere);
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
        let folders = self.folders.len();
        self.folders.extend(marks.folders);
        let read = read(self);
        self.folders.truncate(folders);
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
            return Err(self.fail_at(self.at));
        }
        self.settings(marks, whole_file)
    }

    fn settings(&mut self, marks: &mut Marks, whole_file: bool) -> Res<()> {
        loop {
            self.directive_key(marks, whole_file)?;
            self.flat_space();
            match self.peek() {
                None | Some('\n' | '\r') => return Ok(()),
                Some('#') => break,
                Some(c) if c.is_alphabetic() || c == '-' => {}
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
        let length = self.eat_while(|c| c.is_alphabetic() || c == '-');
        if length == 0 || self.peek() != Some('=') {
            return Err(self.fail());
        }
        let key: String = self.slice(start, self.at).iter().collect();
        self.at += 1;
        match key.as_str() {
            "disable" => self.quoted(|reader, stop| reader.disabled_codes(marks, stop)),
            "enable" => self.quoted(|reader, _| reader.enabled_checks(whole_file)),
            "shell" | "source" | "source-path" => self.named_setting(&key, marks, whole_file),
            "external-sources" | "extended-analysis" => self.switch(&key, whole_file),
            _ => {
                self.note_at(1107, start);
                _ = self.eat_while(|c| !c.is_whitespace());
                Ok(())
            }
        }
    }

    fn setting(&mut self, stop: Option<usize>) -> String {
        let start = self.at;
        match stop {
            Some(stop) => self.at = stop,
            None => _ = self.eat_while(|c| !matches!(c, ' ' | '\t' | '\n')),
        }
        self.slice(start, self.at).iter().collect()
    }

    fn named_setting(&mut self, key: &str, marks: &mut Marks, whole_file: bool) -> Res<()> {
        let start = self.at;
        let value = self.quoted(|reader, stop| Ok(reader.setting(stop)))?;
        if value.is_empty() {
            return Err(self.fail());
        }
        if whole_file && self.shebang.is_none() && value.ends_with('\r') {
            self.note_at(1017, self.at - 1);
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
            "source-path" => marks.folders.push(value),
            _ => {}
        }
        Ok(())
    }

    fn switch(&mut self, key: &str, whole_file: bool) -> Res<()> {
        let start = self.at;
        let value = self.quoted(|reader, _| match reader.letters(false) {
            value if value.is_empty() => Err(reader.fail()),
            value => Ok(value),
        })?;
        if key == "extended-analysis" {
            let analysis = Analysis::from_name(&value);
            if analysis.is_none() {
                self.note_at(1146, start);
            }
            if whole_file {
                self.directives.analysis = self.directives.analysis.or(analysis);
            }
            return Ok(());
        }
        let on = match value.as_str() {
            "true" => true,
            "false" => false,
            _ => {
                self.note_at(1145, start);
                return Ok(());
            }
        };
        if self.config {
            _ = self.directives.external.get_or_insert(on);
        } else if on {
            self.note_at(1144, start);
        }
        Ok(())
    }

    fn flat_space(&mut self) {
        while let Some(c) = self.peek() {
            if is_wide_space(c) {
                self.note_at(1018, self.at);
            } else if !is_space(c) {
                return;
            }
            self.at += 1;
        }
    }

    fn quoted<T>(&mut self, read: impl FnOnce(&mut Self, Option<usize>) -> Res<T>) -> Res<T> {
        let Some(quote @ ('"' | '\'')) = self.peek() else {
            return read(self, None);
        };
        self.at += 1;
        let start = self.at;
        let length = self.eat_while(|c| c != quote && c != '\n');
        let stop = self.at;
        if length == 0 || self.peek() != Some(quote) {
            return Err(self.fail());
        }
        self.at = start;
        let value = read(self, Some(stop))?;
        self.at = stop + 1;
        Ok(value)
    }

    fn letters(&mut self, dashes: bool) -> String {
        let start = self.at;
        _ = self.eat_while(|c| c.is_alphabetic() || (dashes && c == '-'));
        self.slice(start, self.at).iter().collect()
    }

    fn enabled_checks(&mut self, whole_file: bool) -> Res<()> {
        loop {
            let name = self.letters(true);
            if name.is_empty() {
                return Ok(());
            }
            if whole_file {
                self.directives.enabled.push(name);
            }
            if !self.eat(",") {
                return Ok(());
            }
            if !self.peek().is_some_and(|c| c.is_alphabetic() || c == '-') {
                return Err(self.fail());
            }
        }
    }

    fn disabled_codes(&mut self, marks: &mut Marks, stop: Option<usize>) -> Res<()> {
        let mut first = stop.is_none();
        loop {
            let start = self.at;
            _ = self.eat_while(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            let text: String = self.slice(start, self.at).iter().collect();
            if text.is_empty() && first {
                return Ok(());
            }
            let ends = stop.is_none_or(|stop| self.at == stop || self.peek() == Some(','));
            let Some(mark) = range(&text).filter(|_| ends) else {
                if let Some(stop) = stop {
                    self.at = stop + 1;
                } else {
                    _ = self.eat_while(|c| c.is_ascii_alphanumeric() || c == ',');
                }
                return Err(self.fail());
            };
            marks.codes.push(mark);
            first = false;
            if !self.eat(",") {
                return Ok(());
            }
        }
    }
}
