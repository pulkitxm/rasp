use std::iter::Peekable;
use std::str::Chars;

pub(super) type Words = Vec<String>;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Command {
    pub(super) words: Words,
    pub(super) writes: Vec<String>,
    pub(super) is_wrapped: bool,
    pub(super) is_module: bool,
    pub(super) through_xargs: bool,
    pub(super) scope: Vec<usize>,
    pub(super) sets: Vec<(String, String)>,
    pub(super) defines: Option<String>,
    pub(super) given_to_uv: Option<Words>,
    pub(super) given_to_a_manager: Option<(&'static str, Words)>,
}

pub(super) fn joined(script: &str) -> String {
    let mut whole = String::with_capacity(script.len());
    let mut goes_on = false;
    for line in script.split_inclusive('\n') {
        let is_comment = !goes_on && line.trim_start().starts_with('#');
        let text = line
            .strip_suffix('\n')
            .map(|text| text.strip_suffix('\r').unwrap_or(text));
        let marks = text.map_or(0, |text| text.len() - text.trim_end_matches('\\').len());
        goes_on = !is_comment && marks % 2 == 1;
        if let Some(text) = text
            .and_then(|text| text.strip_suffix('\\'))
            .filter(|_| goes_on)
        {
            whole.push_str(text);
            whole.push(' ');
        } else {
            whole.push_str(line);
        }
    }
    whole
}

const DEEPEST: usize = 60;
pub(super) const SHELLS: &[&str] = &["sh", "bash", "zsh", "dash", "ksh"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Quote {
    Single,
    Double,
    Escaped,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Into {
    #[default]
    Words,
    Writes,
    Reads,
}

#[derive(Debug, Default)]
struct Line {
    words: Words,
    writes: Vec<String>,
    reads: Vec<String>,
    word: String,
    into: Into,
    cases: usize,
    awaits_pattern: bool,
}

impl Line {
    fn is_in_a_test(&self) -> bool {
        self.words.iter().any(|word| word == "[[") && !self.words.iter().any(|word| word == "]]")
    }

    fn is_in_a_pattern(&self) -> bool {
        let is_case = self.words.iter().find(|word| !is_keyword(word));
        let starts_one = is_case.is_some_and(|word| word == "case")
            && (self.words.iter().any(|word| word == "in") || self.word == "in");
        let ends_all = self.words.is_empty() && self.word == "esac"
            || self.words.first().is_some_and(|word| word == "esac");
        starts_one || self.awaits_pattern && !ends_all
    }

    fn end_pattern(&mut self, scope: &[usize]) -> Option<Command> {
        self.end_word();
        let opens = self
            .words
            .iter()
            .find(|word| !is_keyword(word))
            .is_some_and(|word| word == "case");
        self.awaits_pattern = false;
        if opens {
            return self.end(scope);
        }
        self.words.clear();
        None
    }

    fn end_word(&mut self) {
        if self.word.is_empty() {
            return;
        }
        let word = std::mem::take(&mut self.word);
        match std::mem::take(&mut self.into) {
            Into::Words => self.words.push(word),
            Into::Writes => self.writes.push(word),
            Into::Reads => self.reads.push(word),
        }
    }

    fn end(&mut self, scope: &[usize]) -> Option<Command> {
        self.end_word();
        self.into = Into::Words;
        let mut words = std::mem::take(&mut self.words);
        let reads = std::mem::take(&mut self.reads);
        let writes = std::mem::take(&mut self.writes);
        let first = words.iter().find(|word| !is_keyword(word));
        match first.map(String::as_str) {
            Some("case") => {
                self.cases += 1;
                self.awaits_pattern = words.last().is_some_and(|word| word == "in");
            }
            Some("esac") => {
                self.cases = self.cases.saturating_sub(1);
                self.awaits_pattern = false;
            }
            _ => {}
        }
        if first.is_some_and(|word| SHELLS.contains(&program(word))) {
            words.extend(reads);
        }
        let command = unwrapped(&words);
        let is_empty = command.words.is_empty()
            && writes.is_empty()
            && command.sets.is_empty()
            && command.defines.is_none();
        (!is_empty).then(|| Command {
            writes,
            scope: scope.to_vec(),
            ..command
        })
    }
}

struct Heredoc {
    mark: String,
    is_literal: bool,
    is_indented: bool,
}

struct Parser<'a> {
    chars: Peekable<Chars<'a>>,
    found: Vec<Command>,
    heredocs: Vec<Heredoc>,
    scope: Vec<usize>,
    scopes: usize,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            chars: text.chars().peekable(),
            found: Vec::new(),
            heredocs: Vec::new(),
            scope: Vec::new(),
            scopes: 0,
        }
    }

    fn nest(&mut self) {
        if self.scope.len() >= DEEPEST {
            return;
        }
        self.scopes += 1;
        self.scope.push(self.scopes);
        self.block(true);
        _ = self.scope.pop();
    }

    fn absorb(&mut self, found: Vec<Command>) {
        self.scopes += 1;
        let mut outer = self.scope.clone();
        outer.push(self.scopes);
        self.found.extend(found.into_iter().map(|command| Command {
            scope: outer.iter().chain(&command.scope).copied().collect(),
            ..command
        }));
    }

    fn arithmetic(&mut self) {
        drop(self.enclosed('(', ')', true));
    }

    fn enclosed(&mut self, open: char, close: char, is_quoted: bool) -> String {
        let mut text = String::new();
        let mut depth = 1_usize;
        let mut quote = None;
        while let Some(c) = self.chars.next() {
            if c == '\\' {
                text.push(c);
                text.extend(self.chars.next());
                continue;
            }
            if c == '"' || c == '\'' && !is_quoted {
                quote = match quote {
                    None => Some(c),
                    Some(open) if open == c => None,
                    other => other,
                };
            }
            if quote.is_some() {
                text.push(c);
                continue;
            }
            if c == open {
                depth += 1;
            } else if c == close {
                depth -= 1;
            }
            if depth == 0 {
                break;
            }
            text.push(c);
        }
        if depth > 0 {
            self.found.push(Command {
                words: vec!["$".to_owned()],
                scope: self.scope.clone(),
                ..Command::default()
            });
        }
        if self.scope.len() < DEEPEST && text.contains(['$', '`']) {
            let mut inner = Parser::new(&text);
            inner.scope.clone_from(&self.scope);
            inner.expansions();
            let found = inner.without(self.scope.len());
            self.absorb(found);
        }
        text
    }

    fn without(self, outer: usize) -> Vec<Command> {
        self.found
            .into_iter()
            .map(|command| Command {
                scope: command.scope.into_iter().skip(outer).collect(),
                ..command
            })
            .collect()
    }

    fn substitution(&mut self) {
        if self.chars.next_if_eq(&'(').is_some() {
            self.arithmetic();
            _ = self.chars.next_if_eq(&')');
        } else {
            self.nest();
        }
    }

    fn backticks(&mut self) {
        let mut text = String::new();
        while let Some(c) = self.chars.next() {
            match c {
                '`' => break,
                '\\' if self.chars.peek() == Some(&'`') => text.extend(self.chars.next()),
                c => text.push(c),
            }
        }
        if self.scope.len() < DEEPEST {
            let mut inner = Parser::new(&text);
            inner.scope.clone_from(&self.scope);
            inner.block(false);
            let found = inner.without(self.scope.len());
            self.absorb(found);
        }
    }

    fn expansions(&mut self) {
        while let Some(c) = self.chars.next() {
            match c {
                '\\' => _ = self.chars.next(),
                '`' => self.backticks(),
                '$' if self.chars.next_if_eq(&'(').is_some() => self.substitution(),
                _ => {}
            }
        }
    }

    fn escape(&mut self, line: &mut Line) {
        match self.chars.next() {
            Some('\n') | None => {}
            Some('\r') if self.chars.next_if_eq(&'\n').is_some() => {}
            Some(c) => line.word.push(c),
        }
    }

    fn redirect(&mut self, line: &mut Line) {
        if line.word.chars().all(|c| c.is_ascii_digit()) {
            line.word.clear();
        } else {
            line.end_word();
        }
        while self.chars.next_if(|c| matches!(c, '>' | '|')).is_some() {}
        if self.chars.next_if_eq(&'&').is_some() {
            let is_copy = self
                .chars
                .peek()
                .is_some_and(|c| c.is_ascii_digit() || *c == '-');
            while self
                .chars
                .next_if(|c| c.is_ascii_digit() || *c == '-')
                .is_some()
            {}
            if is_copy {
                return;
            }
        }
        line.into = Into::Writes;
    }

    fn input(&mut self, line: &mut Line) {
        line.end_word();
        if self.chars.next_if_eq(&'(').is_some() {
            self.nest();
            line.word.push('$');
            return;
        }
        if self.chars.next_if_eq(&'<').is_none() {
            if self.chars.next_if_eq(&'&').is_none() {
                line.into = Into::Reads;
            }
            return;
        }
        if self.chars.next_if_eq(&'<').is_some() {
            return;
        }
        let is_indented = self.chars.next_if_eq(&'-').is_some();
        while self.chars.next_if(|c| matches!(c, ' ' | '\t')).is_some() {}
        let mut mark = String::new();
        let mut is_literal = false;
        let mut quote = None;
        while let Some(c) = self.chars.next_if(|c| {
            quote.is_some() && *c != '\n'
                || !c.is_whitespace() && !matches!(c, ';' | '|' | '&' | '(' | ')' | '<' | '>')
        }) {
            match (quote, c) {
                (Some(open), c) if c == open => quote = None,
                (None, '\'' | '"') => {
                    is_literal = true;
                    quote = Some(c);
                }
                (None, '\\') => is_literal = true,
                _ => mark.push(c),
            }
        }
        self.heredocs.push(Heredoc {
            mark,
            is_literal,
            is_indented,
        });
    }

    fn bodies(&mut self) {
        for heredoc in std::mem::take(&mut self.heredocs) {
            let mut body = String::new();
            while self.chars.peek().is_some() {
                let mut text = String::new();
                for c in self.chars.by_ref().take_while(|c| *c != '\n') {
                    text.push(c);
                }
                let shown = text.trim_end_matches('\r');
                let shown = if heredoc.is_indented {
                    shown.trim_start_matches('\t')
                } else {
                    shown
                };
                if shown == heredoc.mark {
                    break;
                }
                body.push_str(&text);
                body.push('\n');
            }
            if !heredoc.is_literal && self.scope.len() < DEEPEST {
                let mut inner = Parser::new(&body);
                inner.scope.clone_from(&self.scope);
                inner.expansions();
                let found = inner.without(self.scope.len());
                self.absorb(found);
            }
        }
    }

    fn end(&mut self, line: &mut Line) {
        let command = line.end(&self.scope);
        self.found.extend(command);
    }

    fn block(&mut self, is_nested: bool) {
        let mut line = Line::default();
        let mut quote: Option<Quote> = None;
        while let Some(c) = self.chars.next() {
            match (quote, c) {
                (Some(Quote::Single | Quote::Escaped), '\'') | (Some(Quote::Double), '"') => {
                    quote = None;
                }
                (Some(Quote::Escaped), '\\') => line.word.extend(self.chars.next()),
                (Some(Quote::Single | Quote::Escaped), _) => line.word.push(c),
                (_, '\\') => self.escape(&mut line),
                (_, '$') if self.chars.next_if_eq(&'(').is_some() => {
                    self.substitution();
                    line.word.push('$');
                }
                (_, '$') if self.chars.next_if_eq(&'{').is_some() => {
                    let inside = self.enclosed('{', '}', quote.is_some());
                    line.word.push_str("${");
                    line.word.push_str(&inside);
                    line.word.push('}');
                }
                (None, '$') if self.chars.next_if_eq(&'\'').is_some() => {
                    quote = Some(Quote::Escaped);
                }
                (_, '`') => {
                    self.backticks();
                    line.word.push('$');
                }
                (None, '\'') => quote = Some(Quote::Single),
                (None, '"') => quote = Some(Quote::Double),
                (None, '#') if line.word.is_empty() => {
                    while self.chars.next_if(|c| *c != '\n').is_some() {}
                }
                (None, '(' | ')' | '|' | '&' | '<' | '>') if line.is_in_a_test() => {
                    line.word.push(c);
                }
                (None, '(' | '|') if line.is_in_a_pattern() => line.end_word(),
                (None, ')') if line.is_in_a_pattern() => {
                    let command = line.end_pattern(&self.scope);
                    line.awaits_pattern = false;
                    self.found.extend(command);
                }
                (None, '&') if self.chars.peek() == Some(&'>') => line.end_word(),
                (None, '>') => self.redirect(&mut line),
                (None, '<') => self.input(&mut line),
                (None, '\n') => {
                    self.end(&mut line);
                    self.bodies();
                }
                (None, '(') if line.word.ends_with('=') => {
                    drop(self.enclosed('(', ')', false));
                    line.word.push('$');
                }
                (None, '(') if !line.word.is_empty() && self.chars.next_if_eq(&')').is_some() => {
                    line.words.insert(0, "function".to_owned());
                    self.end(&mut line);
                }
                (None, '(') => {
                    self.end(&mut line);
                    if self.chars.next_if_eq(&'(').is_some() {
                        self.arithmetic();
                        _ = self.chars.next_if_eq(&')');
                    } else {
                        self.nest();
                    }
                }
                (None, ')') => {
                    self.end(&mut line);
                    if is_nested && line.cases == 0 {
                        return;
                    }
                }
                (None, ';') => {
                    self.end(&mut line);
                    let ends_an_arm = self.chars.next_if(|c| matches!(c, ';' | '&')).is_some();
                    if ends_an_arm {
                        _ = self.chars.next_if_eq(&'&');
                    }
                    line.awaits_pattern |= ends_an_arm && line.cases > 0;
                }
                (None, '|' | '&') => self.end(&mut line),
                (None, _) if c.is_whitespace() => line.end_word(),
                _ => line.word.push(c),
            }
        }
        self.end(&mut line);
    }
}

pub(super) fn commands(script: &str) -> Vec<Command> {
    let mut parser = Parser::new(script);
    parser.block(false);
    parser.found
}

const KEYWORDS: &[&str] = &[
    "if", "then", "else", "elif", "while", "until", "do", "!", "{", "coproc",
];

fn is_keyword(word: &str) -> bool {
    KEYWORDS.contains(&word)
}

const WRAPPERS: &[&[&str]] = &[
    &["time"],
    &["exec"],
    &["command"],
    &["env"],
    &["nohup"],
    &["flock"],
    &["watch"],
    &["busybox"],
    &["chronic"],
    &["unbuffer"],
    &["setsid"],
    &["ionice"],
    &["caffeinate"],
    &["builtin"],
    &["nice"],
    &["timeout"],
    &["gtimeout"],
    &["stdbuf"],
    &["retry"],
    &["xargs"],
    &["xvfb-run"],
    &["cross-env"],
    &["dotenv"],
    &["shx"],
    &["npx"],
    &["bunx"],
    &["uvx"],
    &["pnpx"],
    &["bun", "x"],
    &["npm", "exec"],
    &["npm", "x"],
    &["pnpm", "exec"],
    &["pnpm", "dlx"],
    &["yarn", "exec"],
    &["yarn", "dlx"],
    &["uv", "run"],
    &["poetry", "run"],
    &["pipenv", "run"],
    &["pdm", "run"],
    &["hatch", "run"],
    &["pipx", "run"],
    &["bundle", "exec"],
    &["mise", "exec"],
    &["dotnet", "tool", "run"],
    &["c8"],
    &["nyc"],
    &["valgrind"],
    &["bear"],
    &["conda", "run"],
    &["mamba", "run"],
    &["micromamba", "run"],
    &["coverage", "run"],
];

fn reports_only(wrapper: &[&str], after: &[String]) -> bool {
    const REPORTS: &[&str] = &["check-coverage", "help", "instrument", "merge", "report"];
    let first = after.iter().find(|word| !word.starts_with('-'));
    matches!(wrapper, ["c8" | "nyc"]) && first.is_none_or(|word| REPORTS.contains(&word.as_str()))
}

pub(super) fn assignment(word: &str) -> Option<(&str, &str)> {
    let (name, value) = word.split_once('=')?;
    let name = name.strip_suffix('+').unwrap_or(name);
    let name = name.split_once('[').map_or(name, |(name, _)| name);
    let is_name = !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    is_name.then_some((name, value))
}

fn is_duration(word: &str) -> bool {
    let number = word.trim_end_matches(['s', 'm', 'h', 'd']);
    !number.is_empty() && number.chars().all(|c| c.is_ascii_digit() || c == '.')
}

fn values_of(wrapper: &str) -> &'static [&'static str] {
    match wrapper {
        "xargs" => &["-I", "-n", "-P", "-L", "-d", "-s", "-a", "-E"],
        "env" => &["-u", "--unset", "-C", "--chdir"],
        "timeout" | "gtimeout" => &["-s", "--signal", "-k", "--kill-after"],
        "nice" => &["-n", "--adjustment"],
        "ionice" => &["-c", "--class", "-n", "--classdata"],
        "stdbuf" => &["-i", "-o", "-e", "--input", "--output", "--error"],
        "time" => &["-f", "--format", "-o", "--output"],
        "exec" => &["-a"],
        "watch" => &["-n", "--interval"],
        "caffeinate" => &["-t", "-w"],
        "dotenv" => &["-e", "-f", "-v"],
        "xvfb-run" => &[
            "-e",
            "--error-file",
            "-f",
            "--auth-file",
            "-n",
            "--server-num",
            "-p",
            "--xauth-protocol",
            "-s",
            "--server-args",
            "-w",
            "--wait",
        ],
        "npx" | "bunx" | "pnpx" | "npm" | "bun" | "pnpm" | "yarn" => &[
            "-p",
            "--package",
            "-w",
            "--workspace",
            "--filter",
            "-F",
            "-C",
            "--dir",
        ],
        "uv" | "uvx" => super::known::UV_VALUES,
        "pipx" => &["--spec", "--python"],
        "poetry" => &["-C", "--directory", "-P", "--project"],
        "pdm" => &["-p", "--project"],
        "hatch" => &["-e", "--env"],
        "conda" | "mamba" | "micromamba" => &["-n", "--name", "-p", "--prefix", "--cwd"],
        "bear" => &["-o", "--output"],
        "coverage" => &[
            "--concurrency",
            "--context",
            "--data-file",
            "--include",
            "--omit",
            "--rcfile",
            "--source",
        ],
        "c8" | "nyc" => &[
            "-c",
            "--config",
            "--cwd",
            "-e",
            "--extension",
            "-i",
            "--require",
            "-n",
            "--include",
            "-o",
            "-r",
            "--report-dir",
            "--reports-dir",
            "--reporter",
            "--nycrc-path",
            "-t",
            "--temp-dir",
            "--temp-directory",
            "-x",
            "--exclude",
        ],
        _ => &[],
    }
}

fn is_python(word: &str) -> bool {
    let name = program(word);
    let name = name.rsplit_once('}').map_or(name, |(_, name)| name);
    name == "py" || name.starts_with("python")
}

const PYTHON_FLAGS: &str = "bBdEiIOPqRsSuvx";

fn are_python_flags(flags: &str) -> bool {
    flags.chars().all(|flag| PYTHON_FLAGS.contains(flag))
}

fn python_program(words: &[String], last: char) -> Option<usize> {
    let (_, rest) = words.split_first().filter(|(first, _)| is_python(first))?;
    let mut skip = false;
    let at = rest.iter().position(|word| {
        let is_value = std::mem::replace(&mut skip, matches!(word.as_str(), "-W" | "-X"));
        let flags = word.strip_prefix('-').unwrap_or_default();
        let is_setting = flags.starts_with(['W', 'X']);
        let goes_on = !flags.is_empty() && are_python_flags(flags);
        !is_value && !is_setting && !goes_on
    })?;
    let found = rest.get(at)?.strip_prefix('-')?.strip_suffix(last)?;
    are_python_flags(found).then_some(at + 1)
}

fn unwrapped(words: &[String]) -> Command {
    let mut command = Command::default();
    let mut values: &[&str] = &[];
    let mut rest = words;
    let mut runs_python = false;
    let mut in_environment = false;
    while let Some((first, after)) = rest.split_first() {
        if first == "function" {
            command.defines = after.first().cloned();
            rest = after.get(1..).unwrap_or_default();
            continue;
        }
        if first == "command"
            && after
                .first()
                .is_some_and(|flag| flag == "-v" || flag == "-V")
        {
            break;
        }
        if let Some((name, value)) = assignment(first) {
            let is_whole = !first.contains("+=") && !first.contains('[');
            let value = if is_whole { value } else { "$" };
            command.sets.push((name.to_owned(), value.to_owned()));
        }
        if values.contains(&first.as_str()) {
            rest = after.get(1..).unwrap_or_default();
            continue;
        }
        let is_flag = command.is_wrapped && first.starts_with('-');
        let is_time = command.is_wrapped && is_duration(first);
        if assignment(first).is_some() || is_keyword(first) || is_flag || is_time {
            if runs_python && first == "-m" {
                command.is_module = true;
            }
            rest = after;
            continue;
        }
        if let Some(at) = python_program(rest, 'm') {
            command.is_wrapped = true;
            command.is_module = true;
            values = &[];
            rest = rest.get(at + 1..).unwrap_or_default();
            continue;
        }
        let wrapper = WRAPPERS.iter().find(|wrapper| {
            wrapper.iter().enumerate().all(|(at, wanted)| {
                rest.get(at)
                    .is_some_and(|word| word == wanted || at == 0 && program(word) == *wanted)
            })
        });
        let wrapper = wrapper.filter(|wrapper| !reports_only(wrapper, after));
        let Some(wrapper) = wrapper else {
            break;
        };
        runs_python = *wrapper == ["coverage", "run"];
        command.is_wrapped = true;
        command.is_module = false;
        command.through_xargs |= *wrapper == ["xargs"];
        values = wrapper.first().map_or(&[], |name| values_of(name));
        rest = rest.get(wrapper.len()..).unwrap_or_default();
        if *wrapper == ["uv", "run"] {
            command.given_to_uv = Some(rest.to_vec());
        }
        if let [manager @ ("hatch" | "pdm"), "run"] = *wrapper {
            command.given_to_a_manager = Some((manager, rest.to_vec()));
            let filters = rest.iter().take_while(|word| word.starts_with('+')).count();
            rest = rest.get(filters..).unwrap_or_default();
            in_environment = *manager == "hatch";
        }
        if *wrapper == ["flock"] {
            let options = rest.iter().take_while(|word| word.starts_with('-')).count();
            rest = rest.get(options + 1..).unwrap_or_default();
        }
    }
    command.words = rest.to_vec();
    if let Some(first) = command.words.first_mut().filter(|_| in_environment)
        && let Some((_, called)) = first.split_once(':')
    {
        *first = called.to_owned();
    }
    if let Some(flag) = python_program(rest, 'c').and_then(|at| command.words.get_mut(at)) {
        "-c".clone_into(flag);
    }
    if runs_python && !command.is_module && !rest.is_empty() {
        command.words.insert(0, "python".to_owned());
    }
    command
}

pub(super) fn program(word: &str) -> &str {
    if let Some((scope, name)) = word.strip_prefix('@').and_then(|word| word.split_once('/')) {
        return if name.starts_with("cli") {
            scope
        } else {
            program(name)
        };
    }
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
    let name = name.split_once('@').map_or(name, |(name, _)| name);
    name.strip_suffix(".exe")
        .or_else(|| name.strip_suffix(".cmd"))
        .or_else(|| name.strip_suffix(".bat"))
        .unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::commands;

    fn words(script: &str) -> Vec<Vec<String>> {
        commands(script)
            .into_iter()
            .map(|command| command.words)
            .filter(|words| !words.is_empty())
            .collect()
    }

    #[test]
    fn splits_scripts_into_commands() {
        assert_eq!(
            words("FOO=1 npm test && (cd web; yarn build) # npm publish\necho \"a; b\""),
            [
                vec!["npm", "test"],
                vec!["cd", "web"],
                vec!["yarn", "build"],
                vec!["echo", "a; b"],
            ],
            "separators"
        );
        assert_eq!(
            words("echo it\\'s; git push"),
            [vec!["echo", "it's"], vec!["git", "push"]],
            "an escaped quote"
        );
        assert_eq!(
            words("V=\"$(git push \")\" origin)\""),
            [vec!["git", "push", ")", "origin"]],
            "a command inside double quotes"
        );
        assert_eq!(
            words("npx --yes vercel --prod; timeout 60 git push; python -m twine upload x"),
            [
                vec!["vercel", "--prod"],
                vec!["git", "push"],
                vec!["twine", "upload", "x"],
            ],
            "wrappers"
        );
    }

    #[test]
    fn a_body_a_comment_or_a_quote_hides_nothing() {
        for script in [
            "cat > notes.txt <<EOF\nDon't edit\nEOF\ngit push",
            "cat <<'EOF' | sort\n$(it's\nEOF\ngit push",
            "cat <<-EOF\n\tisn't\n\tEOF\ngit push",
            "echo $'it\\'s'; git push",
            "# a comment \\\ngit push",
            "X=\"$(cat <<'EOF'\nit's\nEOF\n)\"\ngit push",
            "function f { git push; }; f",
            "f() { git push; }",
            "echo $((1 << 3))\ngit push",
            "case $x in a) echo 'b';; (c) echo d;; esac; git push",
            "echo $(case $x in a) echo b;; esac); git push",
            "cat <<EOF\n$(git push)\nEOF",
            "cat <<EOF\r\nit's\r\nEOF\r\ngit push",
            "while read -r x; do git push; done < <(ls)",
            "ls | xargs -I {} git push",
        ] {
            assert!(
                words(script).iter().any(|words| words == &["git", "push"]),
                "{script}: {:?}",
                words(script)
            );
        }
        assert_eq!(
            words("cat <<EOF\ngit push\nEOF"),
            [vec!["cat"]],
            "a body is not a command"
        );
        let deep = "(".repeat(20_000);
        assert!(
            words(&deep).iter().all(|words| words == &["$"]),
            "deep nesting"
        );
    }

    #[test]
    fn commands_know_the_subshell_they_run_in() {
        let scopes: Vec<usize> = commands("a; (b; (c)); d; $(e); f")
            .into_iter()
            .map(|command| command.scope.len())
            .collect();
        assert_eq!(scopes, [0, 1, 2, 0, 1, 0, 0]);
    }

    #[test]
    fn names_the_files_a_command_writes() {
        let found = commands("echo a 2>&1 >one.txt; b &>> two.txt; c 2>/dev/null");
        let writes: Vec<Vec<String>> = found.into_iter().map(|command| command.writes).collect();
        assert_eq!(
            writes,
            [vec!["one.txt"], vec!["two.txt"], vec!["/dev/null"]],
            "redirects"
        );
    }
}
