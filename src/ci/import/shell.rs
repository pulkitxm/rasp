use std::iter::Peekable;
use std::str::Chars;

pub(super) type Words = Vec<String>;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Command {
    pub(super) words: Words,
    pub(super) writes: Vec<String>,
    pub(super) is_wrapped: bool,
    pub(super) through_xargs: bool,
}

pub(super) fn joined(script: &str) -> String {
    script.replace("\\\r\n", " ").replace("\\\n", " ")
}

#[derive(Debug, Default)]
struct Reader {
    found: Vec<Command>,
    words: Words,
    writes: Vec<String>,
    word: String,
    into_file: bool,
}

impl Reader {
    fn end_word(&mut self) {
        if self.word.is_empty() {
            return;
        }
        let word = std::mem::take(&mut self.word);
        if self.into_file {
            self.into_file = false;
            self.writes.push(word);
        } else {
            self.words.push(word);
        }
    }

    fn end_command(&mut self) {
        self.end_word();
        self.into_file = false;
        let command = unwrapped(&std::mem::take(&mut self.words));
        let writes = std::mem::take(&mut self.writes);
        if !command.words.is_empty() || !writes.is_empty() {
            self.found.push(Command { writes, ..command });
        }
    }

    fn nested(&mut self, inner: &str) {
        self.found.extend(commands(inner));
        self.word.push('$');
    }

    fn redirect(&mut self, chars: &mut Peekable<Chars<'_>>) {
        if self.word.chars().all(|c| c.is_ascii_digit()) {
            self.word.clear();
        } else {
            self.end_word();
        }
        while chars.next_if(|c| matches!(c, '>' | '|')).is_some() {}
        if chars.next_if_eq(&'&').is_some() {
            while chars.next_if(|c| c.is_ascii_digit() || *c == '-').is_some() {}
        } else {
            self.into_file = true;
        }
    }
}

fn until(chars: &mut Peekable<Chars<'_>>, close: char) -> String {
    let mut inner = String::new();
    let mut depth = 0_usize;
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some('\''), '\'') | (Some('"'), '"') => quote = None,
            (Some('\''), _) => {}
            (_, '\\') => {
                inner.push(c);
                inner.extend(chars.next());
                continue;
            }
            (None, '\'' | '"') => quote = Some(c),
            (None, _) if c == close && depth == 0 => break,
            (None, '(') => depth += 1,
            (None, ')') => depth = depth.saturating_sub(1),
            _ => {}
        }
        inner.push(c);
    }
    inner
}

pub(super) fn commands(script: &str) -> Vec<Command> {
    let text = joined(script);
    let mut chars = text.chars().peekable();
    let mut reader = Reader::default();
    let mut quote: Option<char> = None;
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(open), _) if c == open => quote = None,
            (Some('\''), _) => reader.word.push(c),
            (_, '\\') => reader.word.extend(chars.next()),
            (_, '$') if chars.peek() == Some(&'(') => {
                _ = chars.next();
                reader.nested(&until(&mut chars, ')'));
            }
            (_, '`') => reader.nested(&until(&mut chars, '`')),
            (None, '\'' | '"') => quote = Some(c),
            (None, '#') if reader.word.is_empty() => {
                while chars.next_if(|c| *c != '\n').is_some() {}
            }
            (None, '&') if chars.peek() == Some(&'>') => reader.end_word(),
            (None, '>') => reader.redirect(&mut chars),
            (None, '\n' | ';' | '|' | '&' | '(' | ')') => reader.end_command(),
            (None, _) if c.is_whitespace() => reader.end_word(),
            _ => reader.word.push(c),
        }
    }
    reader.end_command();
    reader.found
}

const KEYWORDS: &[&str] = &[
    "if", "then", "else", "elif", "while", "until", "do", "!", "{",
];

const WRAPPERS: &[&[&str]] = &[
    &["time"],
    &["exec"],
    &["command"],
    &["env"],
    &["nohup"],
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

fn unwrapped(words: &[String]) -> Command {
    let mut command = Command::default();
    let mut rest = words;
    while let Some((first, after)) = rest.split_first() {
        let is_flag = command.is_wrapped && first.starts_with('-');
        let is_time = command.is_wrapped && is_duration(first);
        if is_assignment(first) || KEYWORDS.contains(&first.as_str()) || is_flag || is_time {
            rest = after;
            continue;
        }
        let wrapper = WRAPPERS.iter().find(|wrapper| {
            wrapper
                .iter()
                .enumerate()
                .all(|(at, wanted)| rest.get(at).is_some_and(|word| word == wanted))
        });
        let Some(wrapper) = wrapper else {
            break;
        };
        command.is_wrapped = true;
        command.through_xargs |= *wrapper == ["xargs"];
        rest = rest.get(wrapper.len()..).unwrap_or_default();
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
