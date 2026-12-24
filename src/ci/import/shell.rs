use std::iter::Peekable;
use std::str::Chars;

pub(super) type Words = Vec<String>;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Command {
    pub(super) words: Words,
    pub(super) writes: Vec<String>,
    pub(super) is_wrapped: bool,
    pub(super) through_xargs: bool,
    pub(super) scope: Vec<usize>,
}

pub(super) fn joined(script: &str) -> String {
    script.replace("\\\r\n", " ").replace("\\\n", " ")
}

const DEEPEST: usize = 60;
const SHELLS: &[&str] = &["sh", "bash", "zsh", "dash", "ksh"];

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
}

impl Line {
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
            Some("case") => self.cases += 1,
            Some("esac") => self.cases = self.cases.saturating_sub(1),
            _ => {}
        }
        if first.is_some_and(|word| SHELLS.contains(&program(word))) {
            words.extend(reads);
        }
        let command = unwrapped(&words);
        (!command.words.is_empty() || !writes.is_empty()).then(|| Command {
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
        let mut text = String::new();
        let mut depth = 1_usize;
        for c in self.chars.by_ref() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                break;
            }
            text.push(c);
        }
        if self.scope.len() < DEEPEST && text.contains(['$', '`']) {
            let mut inner = Parser::new(&text);
            inner.scope.clone_from(&self.scope);
            inner.expansions();
            let found = inner.without(self.scope.len());
            self.absorb(found);
        }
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
        while let Some(c) = self.chars.next_if(|c| {
            !c.is_whitespace() && !matches!(c, ';' | '|' | '&' | '(' | ')' | '<' | '>')
        }) {
            if matches!(c, '\'' | '"' | '\\') {
                is_literal = true;
            } else {
                mark.push(c);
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
                (None, '&') if self.chars.peek() == Some(&'>') => line.end_word(),
                (None, '>') => self.redirect(&mut line),
                (None, '<') => self.input(&mut line),
                (None, '\n') => {
                    self.end(&mut line);
                    self.bodies();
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
                (None, ';' | '|' | '&') => self.end(&mut line),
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
    &["yarn", "run"],
    &["uv", "run"],
    &["poetry", "run"],
    &["pipenv", "run"],
    &["pdm", "run"],
    &["hatch", "run"],
    &["pipx", "run"],
    &["bundle", "exec"],
    &["mise", "exec"],
    &["dotnet", "tool", "run"],
    &["python", "-m"],
    &["python3", "-m"],
    &["py", "-m"],
];

fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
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
        "uv" | "uvx" => &[
            "--with",
            "--with-requirements",
            "--with-editable",
            "--from",
            "-p",
            "--python",
            "--extra",
            "--group",
            "--only-group",
            "--project",
            "--package",
            "--directory",
            "--env-file",
            "--index",
            "--index-url",
        ],
        "pipx" => &["--spec", "--python"],
        "poetry" => &["-C", "--directory", "-P", "--project"],
        "pdm" => &["-p", "--project"],
        "hatch" => &["-e", "--env"],
        _ => &[],
    }
}

fn unwrapped(words: &[String]) -> Command {
    let mut command = Command::default();
    let mut values: &[&str] = &[];
    let mut rest = words;
    while let Some((first, after)) = rest.split_first() {
        if first == "function" {
            rest = after.get(1..).unwrap_or_default();
            continue;
        }
        if values.contains(&first.as_str()) {
            rest = after.get(1..).unwrap_or_default();
            continue;
        }
        let is_flag = command.is_wrapped && first.starts_with('-');
        let is_time = command.is_wrapped && is_duration(first);
        if is_assignment(first) || is_keyword(first) || is_flag || is_time {
            rest = after;
            continue;
        }
        let wrapper = WRAPPERS.iter().find(|wrapper| {
            wrapper.iter().enumerate().all(|(at, wanted)| {
                rest.get(at)
                    .is_some_and(|word| word == wanted || at == 0 && program(word) == *wanted)
            })
        });
        let Some(wrapper) = wrapper else {
            break;
        };
        command.is_wrapped = true;
        command.through_xargs |= *wrapper == ["xargs"];
        values = wrapper.first().map_or(&[], |name| values_of(name));
        rest = rest.get(wrapper.len()..).unwrap_or_default();
        if *wrapper == ["flock"] {
            let options = rest.iter().take_while(|word| word.starts_with('-')).count();
            rest = rest.get(options + 1..).unwrap_or_default();
        }
    }
    command.words = rest.to_vec();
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
        assert!(words(&deep).is_empty(), "deep nesting");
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
