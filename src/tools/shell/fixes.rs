use std::path::Path;

#[derive(Clone, Copy)]
pub(super) struct Script {
    bash: bool,
    aliases: bool,
    fixed_text: bool,
}

impl Script {
    pub(super) fn new(path: &Path, text: &str) -> Self {
        let head = text.lines().next().unwrap_or_default();
        let directive = text
            .lines()
            .take_while(|line| line.is_empty() || line.starts_with(['#', '\u{feff}']))
            .find_map(|line| line.split_once("shellcheck shell=").map(|(_, shell)| shell));
        let shell = directive.unwrap_or(head);
        let bash = shell.contains("bash");
        Self {
            bash,
            aliases: shell.contains("ksh")
                || is_ksh_by_settings(path)
                || text.contains("alias")
                || text.contains("BASH_ALIASES")
                || !bash && text.lines().any(reads_another_file),
            fixed_text: Scan::new(text).any(|place| place.is_translated() || place.is_own_file()),
        }
    }

    pub(super) fn keeps_meaning(self, code: u32, text: &str, start: usize, end: usize) -> bool {
        let (Some(before), Some(fixed), Some(after)) =
            (text.get(..start), text.get(start..end), text.get(end..))
        else {
            return false;
        };
        if self.fixed_text || ends_with_dollar(before) {
            return false;
        }
        match code {
            2250 => stays_one_variable(before, fixed, after),
            2006 => !self.aliases && self.leaves_backquotes(fixed),
            _ => false,
        }
    }

    fn leaves_backquotes(self, text: &str) -> bool {
        let inner = text.trim_matches('`');
        let special = ["\\", "#", "|&", "<<", "! !"];
        let words = |c: char| !c.is_alphanumeric() && c != '_';
        let without_here_strings = inner.replace("<<<", "");
        !inner.replace("$(", "").contains('(')
            && !special
                .iter()
                .any(|text| without_here_strings.contains(text))
            && !inner.split(words).any(|word| KEYWORDS.contains(&word))
            && !has_a_number_as_file(inner)
            && (self.bash || reads_alike_in_every_shell(inner))
    }
}

fn is_ksh_by_settings(path: &Path) -> bool {
    let config = |dir: &Path| {
        [".shellcheckrc", "shellcheckrc"]
            .iter()
            .find_map(|name| std::fs::read_to_string(dir.join(name)).ok())
    };
    let nearest = path.ancestors().skip(1).find_map(config);
    let options = std::env::var("SHELLCHECK_OPTS").unwrap_or_default();
    options.contains("ksh")
        || nearest.is_some_and(|config| {
            let mut lines = config.lines().map(str::trim_start);
            lines.any(|line| line.starts_with("shell=") && line.contains("ksh"))
        })
}

const KEYWORDS: [&str; 6] = ["case", "coproc", "esac", "function", "select", "time"];

const NAMES_ITS_FILE: [&str; 21] = [
    "[", "[[", "basename", "bash", "case", "cd", "dash", "dirname", "echo", "ksh", "ls", "mksh",
    "printf", "ps", "pwd", "readlink", "realpath", "sh", "stat", "test", "zsh",
];

const BEFORE_A_COMMAND: [&str; 14] = [
    "!", "builtin", "command", "do", "elif", "else", "env", "exec", "if", "sudo", "then", "until",
    "while", "{",
];

struct Scan<'a> {
    text: &'a str,
    at: usize,
    start: usize,
    frames: Vec<Frame>,
    heredocs: bool,
}

struct Frame {
    double: bool,
    parentheses: usize,
    backquoted: bool,
}

impl Frame {
    const fn new(backquoted: bool) -> Self {
        Self {
            double: false,
            parentheses: 0,
            backquoted,
        }
    }
}

struct Place<'a> {
    command: &'a str,
    rest: &'a str,
    double: bool,
}

impl<'a> Scan<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            at: 0,
            start: 0,
            frames: vec![Frame::new(false)],
            heredocs: text.contains("<<"),
        }
    }

    fn skip_past(&mut self, stop: char) {
        let rest = self.text.get(self.at..).unwrap_or_default();
        self.at += rest
            .find(stop)
            .map_or(rest.len(), |at| at + stop.len_utf8());
    }

    fn enter(&mut self, frame: Frame) {
        self.frames.push(frame);
        self.start = self.at;
    }

    fn leave(&mut self) {
        if self.frames.len() > 1 {
            _ = self.frames.pop();
        }
    }
}

impl<'a> Iterator for Scan<'a> {
    type Item = Place<'a>;

    fn next(&mut self) -> Option<Place<'a>> {
        loop {
            let from = self.at;
            let rest = self.text.get(from..)?;
            let c = rest.chars().next()?;
            self.at += c.len_utf8();
            let frame = self.frames.last_mut()?;
            let double = frame.double;
            match c {
                '\\' => {
                    let next = self
                        .text
                        .get(self.at..)
                        .and_then(|rest| rest.chars().next());
                    self.at += next.map_or(0, char::len_utf8);
                }
                '"' => frame.double = !double,
                '`' if frame.backquoted => self.leave(),
                '`' => self.enter(Frame::new(true)),
                '\'' if !double && !self.heredocs => self.skip_past('\''),
                '#' if !double && self.text.get(..from).is_none_or(starts_a_word) => {
                    self.skip_past('\n');
                    self.start = self.at;
                }
                '(' if !double => {
                    frame.parentheses += 1;
                    self.start = self.at;
                }
                ')' if !double && frame.parentheses > 0 => {
                    frame.parentheses -= 1;
                    self.start = self.at;
                }
                ')' if !double => self.leave(),
                ';' | '|' | '&' | '\n' if !double => self.start = self.at,
                '$' if rest.starts_with("$(") => {
                    self.at += 1;
                    self.enter(Frame::new(false));
                }
                '$' => {
                    return Some(Place {
                        command: self.text.get(self.start..from).unwrap_or_default(),
                        rest,
                        double,
                    });
                }
                _ => {}
            }
        }
    }
}

impl Place<'_> {
    fn is_translated(&self) -> bool {
        let mut after = self.rest.get(1..).unwrap_or_default();
        while let Some(rest) = after.strip_prefix("\\\n") {
            after = rest;
        }
        !self.double && after.starts_with('"')
    }

    fn is_own_file(&self) -> bool {
        const NAMES: [&str; 6] = [
            "$0",
            "${0}",
            "${BASH_SOURCE}",
            "${BASH_SOURCE[0]}",
            "${BASH_SOURCE[@]}",
            "$BASH_SOURCE",
        ];
        let Some(after) = NAMES.iter().find_map(|name| self.rest.strip_prefix(name)) else {
            return false;
        };
        let before = self.command.strip_suffix('"').unwrap_or(self.command);
        let part = self.double && before.len() == self.command.len()
            || !before.is_empty() && !before.ends_with(|c: char| " \t\n=<".contains(c))
            || after.starts_with(|c: char| c.is_alphanumeric() || "_./-:%".contains(c))
            || self.double && !after.starts_with('"');
        if part {
            return false;
        }
        if before.trim_end().ends_with('<') {
            return true;
        }
        before
            .split_whitespace()
            .find(|word| !BEFORE_A_COMMAND.contains(word) && !is_assignment(word))
            .map_or_else(
                || before.ends_with('='),
                |word| !NAMES_ITS_FILE.contains(&word),
            )
    }
}

fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, value)| {
        !value.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_')
    })
}

fn starts_a_word(before: &str) -> bool {
    before.is_empty() || before.ends_with(|c: char| c.is_whitespace() || ";&|()`".contains(c))
}

fn ends_with_dollar(before: &str) -> bool {
    let mut before = before;
    while let Some(rest) = before.strip_suffix("\\\n") {
        before = rest;
    }
    before.ends_with('$')
}

fn stays_one_variable(before: &str, variable: &str, after: &str) -> bool {
    let line = before.rsplit('\n').next().unwrap_or_default();
    let mut open = Vec::new();
    let mut last = ' ';
    for c in line.chars() {
        match c {
            '{' => open.push(last == '$'),
            '}' => drop(open.pop()),
            _ => {}
        }
        last = c;
    }
    let parameter = open.contains(&true);
    let in_braces = open.contains(&false);
    variable.is_ascii()
        && !variable.contains('\\')
        && !after.starts_with('{')
        && !after.starts_with("\\\n")
        && !after.starts_with(|c: char| !c.is_ascii())
        && (!in_braces || !after.starts_with([',', '}']))
        && (!parameter || after.starts_with('}'))
}

fn reads_another_file(line: &str) -> bool {
    let starts = |c: char| c.is_whitespace() || ";&|()`\"'\\{!<>".contains(c);
    let sources = |(at, _): (usize, &str)| {
        let before = line.get(..at).unwrap_or_default();
        let after = line.get(at + 1..).unwrap_or_default();
        let file = after.trim_start_matches(['"', '\'']);
        let operand = file.trim_start();
        (before.is_empty() || before.ends_with(starts))
            && !before.trim_end().ends_with("find")
            && (file.starts_with(['\\', '<', '>'])
                || operand.len() < file.len() && !operand.is_empty())
            && !operand.starts_with([';', '&', '|', ')'])
    };
    !line.trim_start().starts_with('#')
        && (line.match_indices('.').any(sources) || line.split(starts).any(|word| word == "source"))
}

fn reads_alike_in_every_shell(text: &str) -> bool {
    !text.contains("[[")
        && !has_a_bare_brace(text)
        && pairs_match(text, '{', '}')
        && pairs_match(text, '[', ']')
}

fn pairs_match(text: &str, start: char, stop: char) -> bool {
    let mut open = 0_usize;
    for c in text.chars() {
        if c == start {
            open += 1;
        } else if c == stop {
            let Some(left) = open.checked_sub(1) else {
                return false;
            };
            open = left;
        }
    }
    open == 0
}

fn has_a_bare_brace(text: &str) -> bool {
    let (mut single, mut double, mut last) = (false, false, ' ');
    for c in text.chars() {
        if last == '{' && c.is_whitespace() && !single {
            return true;
        }
        single ^= c == '\'' && !double;
        double ^= c == '"' && !single;
        last = c;
    }
    false
}

fn has_a_number_as_file(text: &str) -> bool {
    let mut operator = false;
    let mut number = false;
    for c in text.chars() {
        let redirects = matches!(c, '<' | '>');
        if redirects && number {
            return true;
        }
        number = c.is_ascii_digit() && (operator || number);
        operator = redirects;
    }
    false
}
