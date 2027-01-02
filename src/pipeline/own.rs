use std::path::{Path, PathBuf};
use std::slice::Iter;

use super::Loaded;
use super::around::Around;
use super::config::{Shell, Step, Task};
use super::graph::Node;
use super::programs::{self, Names};
use super::step;

const WITHOUT_EFFECT_ON_PROGRAMS: [&str; 6] = [
    "CI",
    "CLICOLOR",
    "CLICOLOR_FORCE",
    "FORCE_COLOR",
    "NO_COLOR",
    "TERM",
];

const LOAD_THE_PROJECT: [&str; 6] = ["buf", "bundle", "cargo", "dart", "go", "terraform"];

const SETTINGS_OF_OXLINT: [&str; 4] = [
    ".oxlintrc.json",
    ".oxlintrc.jsonc",
    ".rasp.toml",
    "rasp.toml",
];
const LOAD_CODE_OF_OXLINT: [&str; 4] = ["\\u", "extends", "jsPlugins", "js_plugins"];

const STARTS_OF_SETTINGS: [&str; 8] = [
    ".oxlintrc.",
    ".prettierrc",
    ".rasp.toml",
    "oxfmt.config.",
    "oxlint.config.",
    "package.",
    "prettier.config.",
    "rasp.toml",
];

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Word(String),
    And,
    Or,
    Pipe,
    End,
}

const fn is_plain(sign: char) -> bool {
    sign.is_ascii_alphanumeric()
        || matches!(
            sign,
            '_' | '-' | '.' | '/' | ',' | ':' | '@' | '%' | '+' | '='
        )
        || !sign.is_ascii() && !sign.is_whitespace() && !sign.is_control()
}

fn quoted(rest: &mut std::str::Chars<'_>, quote: char, word: &mut String) -> Option<()> {
    loop {
        let sign = rest.next()?;
        if sign == quote {
            return Some(());
        }
        let has_a_meaning = quote == '"' && "$`\\!".contains(sign);
        if has_a_meaning || sign.is_control() {
            return None;
        }
        word.push(sign);
    }
}

fn tokens(script: &str) -> Option<Vec<Token>> {
    let mut found = Vec::new();
    let mut word: Option<String> = None;
    let mut rest = script.chars();
    while let Some(sign) = rest.next() {
        if is_plain(sign) {
            word.get_or_insert_default().push(sign);
            continue;
        }
        if matches!(sign, '\'' | '"') {
            quoted(&mut rest, sign, word.get_or_insert_default())?;
            continue;
        }
        found.extend(word.take().map(Token::Word));
        let mut is_doubled = || {
            let is_next = rest.as_str().starts_with(sign);
            is_next.then(|| rest.next()).is_some()
        };
        match sign {
            ' ' | '\t' => {}
            '&' if is_doubled() => found.push(Token::And),
            '|' if is_doubled() => found.push(Token::Or),
            '|' => found.push(Token::Pipe),
            '\n' if matches!(found.last(), Some(Token::And | Token::Or | Token::Pipe)) => {}
            '\n' if matches!(found.last(), None | Some(Token::End)) => {}
            '\n' => found.push(Token::End),
            ';' if matches!(found.last(), Some(Token::Word(_))) => found.push(Token::End),
            _ => return None,
        }
    }
    found.extend(word.map(Token::Word));
    if found.last() == Some(&Token::End) {
        drop(found.pop());
    }
    Some(found)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Lists,
    Rasp(Step),
    Says,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Read {
    steps: Vec<Step>,
    programs: Vec<&'static str>,
    paths: Vec<String>,
    takes_names: bool,
}

type Options = (&'static [&'static str], &'static [&'static str]);

const fn options(step: Step) -> Options {
    match step {
        Step::Check | Step::Spell => (
            &["--deny-warnings", "--quiet", "--strict", "-q"],
            &["--format", "--rule"],
        ),
        Step::Lint => (
            &["--deny-warnings", "--quiet", "--strict", "-q"],
            &["--format"],
        ),
        Step::Fmt => (&["--check", "--diff", "--quiet", "--strict", "-q"], &[]),
        Step::Loc => (&["--files"], &[]),
        Step::Env => (&["--deny-warnings", "--quiet", "-q"], &["--format"]),
        Step::Schema => (
            &["--deny-warnings", "--offline", "--quiet", "-q"],
            &["--format"],
        ),
        Step::Deadcode => (
            &[
                "--dependencies",
                "--exports",
                "--files",
                "--include-entry-exports",
                "--make-whitelist",
                "--no-deps",
                "--no-exit-code",
                "--production",
                "--sort-by-size",
                "--stats",
                "--strict",
            ],
            &[
                "--exclude",
                "--exclude-path",
                "--ignore-decorators",
                "--ignore-names",
                "--include",
                "--lang",
                "--max-issues",
                "--min-confidence",
                "--reporter",
                "--workspace",
                "-W",
            ],
        ),
        Step::Audit => (&[], &[]),
    }
}

fn is_inside(path: &str) -> bool {
    let has_a_drive = path.chars().nth(1) == Some(':');
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && !has_a_drive
        && path.split('/').all(|folder| folder != "..")
}

fn is_a_pattern_inside(pattern: &str) -> bool {
    let left_out = ["!", "^", "(exclude)"]
        .iter()
        .find_map(|magic| pattern.strip_prefix(':')?.strip_prefix(magic));
    let pattern = left_out.unwrap_or(pattern);
    !pattern.starts_with(':') && is_inside(pattern)
}

fn is_the_program(word: &str, name: &str) -> bool {
    let word = if cfg!(windows) {
        word.strip_suffix(".exe").unwrap_or(word)
    } else {
        word
    };
    word == name
}

impl Read {
    fn rasp(&mut self, mut words: Iter<'_, String>) -> Option<Part> {
        let step = match words.as_slice().first().map(String::as_str) {
            None => Step::Check,
            Some(name) if name.starts_with('-') => Step::Check,
            Some(name) => {
                _ = words.next();
                match name {
                    "check" => Step::Check,
                    "deadcode" => Step::Deadcode,
                    "fmt" => Step::Fmt,
                    "lint" => Step::Lint,
                    "loc" => Step::Loc,
                    "spell" => Step::Spell,
                    "env" if words.next()? == "check" => Step::Env,
                    "schema" if words.next()? == "validate" => Step::Schema,
                    _ => return None,
                }
            }
        };
        let (flags, with_a_value) = options(step);
        let mut are_paths = false;
        while let Some(word) = words.next() {
            if are_paths || !word.starts_with('-') {
                self.paths
                    .push(Some(word).filter(|word| is_inside(word))?.clone());
            } else if word == "--" {
                are_paths = true;
            } else if let Some((name, _)) = word.split_once('=') {
                _ = name.strip_prefix("--")?;
                _ = with_a_value.iter().find(|known| **known == name)?;
            } else if with_a_value.contains(&word.as_str()) {
                _ = words.next().filter(|value| !value.starts_with('-'))?;
            } else if !flags.contains(&word.as_str()) {
                return None;
            }
        }
        self.steps.push(step);
        Some(Part::Rasp(step))
    }

    fn git(&mut self, mut words: Iter<'_, String>) -> Option<Part> {
        _ = words.next().filter(|name| *name == "ls-files")?;
        let mut options = words.by_ref().take_while(|word| *word != "--");
        let is_known = |word: &String| {
            let is_an_option = matches!(
                word.as_str(),
                "-z" | "-c" | "-o" | "--cached" | "--exclude-standard" | "--others"
            );
            is_an_option || !word.starts_with('-') && is_a_pattern_inside(word)
        };
        options.all(is_known).then_some(())?;
        words
            .all(|pattern| is_a_pattern_inside(pattern))
            .then_some(())?;
        self.programs.push("git");
        Some(Part::Lists)
    }

    fn xargs(&mut self, mut words: Iter<'_, String>, before: Option<Part>) -> Option<Part> {
        _ = before.filter(|before| *before == Part::Lists)?;
        let is_a_number =
            |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
        loop {
            let word = words.next()?;
            match word.as_str() {
                "-0" | "--null" | "-r" | "--no-run-if-empty" => {}
                "-n" | "-P" => _ = words.next().filter(|count| is_a_number(count))?,
                _ if is_the_program(word, "rasp") => break,
                _ => {
                    let count = word.strip_prefix("-n").or_else(|| word.strip_prefix("-P"));
                    _ = count.filter(|count| is_a_number(count))?;
                }
            }
        }
        _ = words
            .as_slice()
            .first()
            .filter(|name| !name.starts_with('-'))?;
        self.programs.push("xargs");
        self.takes_names = true;
        self.rasp(words)
    }

    fn command(&mut self, words: &[String], before: Option<Part>) -> Option<Part> {
        let (program, rest) = words.split_first()?;
        let rest = rest.iter();
        match program.as_str() {
            "echo" => Some(Part::Says),
            "set" if matches!(rest.as_slice(), [option] if option == "-e" || option == "-eu") => {
                Some(Part::Says)
            }
            name if is_the_program(name, "rasp") => self.rasp(rest),
            name if is_the_program(name, "git") => self.git(rest),
            name if is_the_program(name, "xargs") => self.xargs(rest, before),
            _ => None,
        }
    }

    fn of(script: &str) -> Option<Self> {
        let mut read = Self::default();
        let mut words = Vec::new();
        let mut before = None;
        for token in tokens(script)?.into_iter().chain([Token::End]) {
            if let Token::Word(word) = token {
                words.push(word);
                continue;
            }
            let part = read.command(&words, before)?;
            before = (token == Token::Pipe).then_some(part);
            words.clear();
        }
        (!read.steps.is_empty()).then_some(read)
    }
}

fn is_a_function_of_the_shell(name: &str) -> bool {
    let name = name.strip_prefix("BASH_FUNC_");
    let name = name.and_then(|name| name.split(['%', '(']).next());
    name.is_some_and(|name| ["echo", "git", "rasp", "set", "xargs"].contains(&name))
}

fn is_plain_here(node: &Node) -> bool {
    let spec = &node.spec;
    let is_known = |name: &String| WITHOUT_EFFECT_ON_PROGRAMS.contains(&name.as_str());
    let runs_a_file_first = || {
        spec.shell == Some(Shell::Bash) && std::env::var_os("BASH_ENV").is_some()
            || std::env::vars_os().any(|(name, _)| {
                let name = name.to_str();
                name.is_some_and(is_a_function_of_the_shell)
            })
    };
    spec.shell != Some(Shell::Pwsh)
        && !spec.setup
        && spec.env_file.is_empty()
        && spec.needs_env.is_empty()
        && spec.env.keys().all(is_known)
        && !runs_a_file_first()
}

fn is_the_same_program(around: &Around, one: &Path, other: &Path) -> bool {
    let real = |path: &Path| dunce::canonicalize(path).ok();
    if real(one).is_some_and(|one| real(other) == Some(one)) {
        return true;
    }
    let length = |path: &Path| path.metadata().ok().map(|meta| meta.len());
    let digest = |path: &Path| around.digest_of_a_tool(path).ok();
    length(one).is_some_and(|one| length(other) == Some(one))
        && digest(one).is_some_and(|one| digest(other) == Some(one))
}

fn is_this_rasp(loaded: &Loaded) -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let moves = |folder: PathBuf| {
        let names_nothing = cfg!(windows) && folder.as_os_str().is_empty();
        !folder.is_absolute() && !names_nothing
    };
    if std::env::split_paths(&path).any(moves) {
        return false;
    }
    let named = programs::first_on_path("rasp");
    let this = std::env::current_exe().ok();
    named
        .zip(this)
        .is_some_and(|(named, this)| is_the_same_program(&loaded.around, &named, &this))
}

fn is_listed(path: &str, files: &[String]) -> bool {
    let path = path
        .strip_prefix("./")
        .unwrap_or(path)
        .trim_end_matches('/');
    matches!(path, "" | ".")
        || files.iter().any(|file| {
            let rest = file.strip_prefix(path);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
}

fn may_be_an_option(name: &str) -> bool {
    let ends_a_word = |sign: char| sign.is_whitespace() || matches!(sign, '"' | '\'' | '\\');
    name.split(ends_a_word).any(|word| word.starts_with('-'))
}

fn loads_code(step: Step, path: &Path) -> bool {
    let name = programs::name_of(path);
    let holds = |marks: &[&str]| {
        rasp_write::read(path).map_or(true, |text| {
            marks
                .iter()
                .any(|mark| memchr::memmem::find(&text, mark.as_bytes()).is_some())
        })
    };
    match step {
        Step::Lint => {
            name.starts_with("oxlint.config.")
                || SETTINGS_OF_OXLINT.contains(&name.as_str()) && holds(&LOAD_CODE_OF_OXLINT)
        }
        Step::Fmt => crate::fmt::may_start_node_for(path),
        _ => false,
    }
}

fn settings_around(node: &Node, loaded: &Loaded, files: &[String]) -> Option<Vec<PathBuf>> {
    let holds_settings = |file: &&String| {
        let name = file.rsplit('/').next().unwrap_or(file);
        STARTS_OF_SETTINGS
            .iter()
            .any(|start| name.starts_with(start))
    };
    let own = files.iter().filter(holds_settings);
    let mut found: Vec<PathBuf> = own.map(|file| node.dir.join(file)).collect();
    let configs = loaded.configs.iter().map(|(path, _)| path);
    found.extend(configs.filter(|path| path.is_file()).cloned());
    if node.spec.inputs.is_some() {
        found.extend(super::cache::files_in(&node.dir).ok()?);
    }
    for folder in step::folders_above(node, loaded) {
        found.extend(super::cache::files_in(folder).ok()?);
    }
    Some(found)
}

fn starts_what_is_known(
    steps: &[Step],
    node: &Node,
    loaded: &Loaded,
    files: &[String],
) -> Option<()> {
    let asks_settings = |step: &&Step| step::has_signs(**step);
    if !steps.iter().any(|step| asks_settings(&step)) {
        return Some(());
    }
    let settings = settings_around(node, loaded, files)?;
    for step in steps.iter().filter(asks_settings) {
        let starts = step::programs_of(*step, &node.dir, files);
        let loads_the_project = LOAD_THE_PROJECT
            .iter()
            .any(|name| starts.contains(*name) && (*step == Step::Lint || *name == "bundle"));
        if loads_the_project || settings.iter().any(|path| loads_code(*step, path)) {
            return None;
        }
    }
    Some(())
}

#[derive(Debug)]
pub(super) struct Own {
    pub(super) steps: Vec<(Step, Node)>,
    pub(super) programs: Names,
}

impl Own {
    pub(super) fn of(node: &Node, loaded: &Loaded, files: &[String]) -> Option<Self> {
        let mut read = Read::of(node.spec.run.as_deref()?)?;
        if !is_plain_here(node)
            || !read.paths.iter().all(|path| is_listed(path, files))
            || read.takes_names && files.iter().any(|name| may_be_an_option(name))
            || !is_this_rasp(loaded)
        {
            return None;
        }
        read.steps.sort_unstable();
        read.steps.dedup();
        starts_what_is_known(&read.steps, node, loaded, files)?;
        let as_step = |step: Step| {
            let spec = Task {
                inputs: node.spec.inputs.clone(),
                outputs: node.spec.outputs.clone(),
                ..Task::builtin(step)
            };
            let node = Node {
                spec,
                ..node.clone()
            };
            (step, node)
        };
        Some(Self {
            steps: read.steps.into_iter().map(as_step).collect(),
            programs: read.programs.into_iter().map(ToOwned::to_owned).collect(),
        })
    }
}

#[cfg(test)]
mod tests;
