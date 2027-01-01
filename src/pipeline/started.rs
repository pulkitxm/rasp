use std::collections::{BTreeMap, BTreeSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};

use super::around::Around;
use super::programs::{Names, add_file, add_length, listed, name_of, programs_in};

const MOST_FILES: usize = 32;
const MOST_NOTED: u64 = 32 << 20;

const OF_THE_SHELL: [&str; 32] = [
    "awk", "basename", "bash", "cat", "chmod", "cp", "cut", "dash", "date", "dirname", "echo",
    "env", "expr", "false", "grep", "head", "id", "ksh", "ls", "mkdir", "mktemp", "mv", "readlink",
    "realpath", "rm", "sed", "sh", "tail", "tr", "true", "uname", "zsh",
];

const OF_THE_MOMENT: [&str; 6] = ["/dev", "/proc", "/run", "/sys", "/var/log", "/var/run"];

#[derive(Debug, Default)]
pub(super) struct Started {
    pub(super) seen: Vec<u8>,
    pub(super) starts: Names,
    known: BTreeSet<PathBuf>,
}

impl Started {
    pub(super) fn add(&mut self, around: &Around, path: &Path) {
        let mut next = vec![path.to_path_buf()];
        while let Some(path) = next.pop() {
            let real = dunce::canonicalize(&path).unwrap_or_else(|_| path.clone());
            let chosen = chosen_by_snap(Path::new("/snap"), &path, &real);
            self.seen.extend(chosen.as_bytes());
            if self.known.len() >= MOST_FILES || !self.known.insert(real.clone()) {
                continue;
            }
            let Ok(text) = text_of_a_script(&real) else {
                add_length(&mut self.seen, &real);
                continue;
            };
            let Some(text) = text else {
                add_binary(around, &mut self.seen, &real);
                continue;
            };
            add_file(around, &mut self.seen, &real);
            let script = Script::read(&path, &real, &text);
            let found = programs_in("", &text).into_iter();
            let found = found.filter(|name| script.is_of_a_shell || !name.contains(' '));
            self.starts.extend(found.map(ToOwned::to_owned));
            self.starts.extend(script.names);
            next.extend(script.files);
        }
    }
}

fn chosen_by_snap(snaps: &Path, path: &Path, real: &Path) -> String {
    if name_of(real) != "snap" {
        return String::new();
    }
    let chosen = snaps.join(name_of(path)).join("current");
    chosen
        .canonicalize()
        .map_or_else(|_| String::new(), |chosen| name_of(&chosen))
}

fn text_of_a_script(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    const LOOK: u64 = 8192;
    const MOST: u64 = 1 << 20;
    let mut file = std::fs::File::open(path)?;
    let mut text = Vec::new();
    _ = file.by_ref().take(LOOK).read_to_end(&mut text)?;
    if memchr::memchr(0, &text).is_some() {
        return Ok(None);
    }
    _ = file.take(MOST).read_to_end(&mut text)?;
    Ok(Some(text))
}

fn add_binary(around: &Around, seen: &mut Vec<u8>, path: &Path) {
    let id = crate::browsers::is_one(path).then(|| build_id(path));
    match id.flatten() {
        Some(id) => {
            seen.extend(name_of(path).as_bytes());
            seen.push(0);
            seen.extend(id);
            add_length(seen, path);
        }
        None => add_file(around, seen, path),
    }
    let app = path
        .ancestors()
        .find(|folder| folder.extension().is_some_and(|end| end == "app"));
    let folder = path.parent().unwrap_or(path);
    let about = [
        app.map(|app| app.join("Contents/Info.plist")),
        app.map(|app| app.join("Contents/Resources/application.ini")),
        Some(folder.join("application.ini")),
    ];
    for file in about.iter().flatten().filter(|file| file.is_file()) {
        add_file(around, seen, file);
    }
    if cfg!(windows) && folder.ends_with("Application") {
        for version in listed(folder).iter().map(|entry| name_of(entry)) {
            if version.contains('.')
                && version
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || byte == b'.')
            {
                seen.extend(version.as_bytes());
                seen.push(0);
            }
        }
    }
}

fn build_id(path: &Path) -> Option<Vec<u8>> {
    const LOOK: u64 = 64 * 1024;
    const NOTE: &[u8] = b"\x03\0\0\0GNU\0";
    let length = std::fs::metadata(path).ok()?.len();
    if length < MOST_NOTED {
        return None;
    }
    let mut start = Vec::new();
    let file = std::fs::File::open(path).ok()?;
    _ = file.take(LOOK).read_to_end(&mut start).ok()?;
    if !start.starts_with(b"\x7fELF") {
        return None;
    }
    let note = memchr::memmem::find(&start, NOTE)?;
    let (before, after) = start.split_at_checked(note)?;
    let size = u32::from_le_bytes(*before.last_chunk()?);
    let size = usize::try_from(size)
        .ok()
        .filter(|size| (8..=64).contains(size))?;
    after.get(NOTE.len()..)?.get(..size).map(<[u8]>::to_vec)
}

#[derive(Debug, Default)]
struct Script {
    is_of_a_shell: bool,
    names: Names,
    files: Vec<PathBuf>,
}

impl Script {
    fn read(path: &Path, real: &Path, text: &[u8]) -> Self {
        let text = String::from_utf8_lossy(text);
        let is_batch = real
            .extension()
            .is_some_and(|end| end.eq_ignore_ascii_case("cmd") || end.eq_ignore_ascii_case("bat"));
        let shebang = text
            .lines()
            .next()
            .and_then(|line| line.strip_prefix("#!"))
            .map(str::trim);
        let mut script = Self::default();
        if let Some(program) = shebang.and_then(|line| line.split_whitespace().next()) {
            let program = Path::new(program);
            let name = name_of(program);
            script.is_of_a_shell = shebang.is_some_and(|line| {
                line.split(['/', ' '])
                    .any(|word| ["sh", "bash", "dash", "ksh", "zsh"].contains(&word))
            });
            if !OF_THE_SHELL.contains(&name.as_str()) && program.is_file() {
                script.files.push(program.to_path_buf());
            }
        } else {
            script.is_of_a_shell = true;
        }
        if script.is_of_a_shell {
            script.follow(path, real, &text, is_batch);
        }
        script
    }

    fn follow(&mut self, path: &Path, real: &Path, text: &str, is_batch: bool) {
        let is_a_comment = |line: &str| {
            let line = line.trim_start().trim_start_matches('@');
            line.starts_with('#') && !is_batch
                || is_batch
                    && (line.starts_with("::")
                        || line
                            .get(..4)
                            .is_some_and(|start| start.eq_ignore_ascii_case("rem ")))
        };
        let mut set = BTreeMap::new();
        let mut lines: Vec<Vec<String>> = Vec::new();
        for line in text.lines().filter(|line| !is_a_comment(line)) {
            let mut words = words(line, is_batch);
            for word in &mut words {
                *word = with_values(word, &set);
            }
            if let [name, value, ..] = words.as_slice()
                && line
                    .trim_start()
                    .strip_prefix(name.as_str())
                    .is_some_and(|rest| rest.starts_with('='))
            {
                drop(set.insert(name.clone(), value.clone()));
            }
            lines.push(words);
        }
        let mut folders: Vec<PathBuf> = [real, path]
            .iter()
            .filter_map(|path| path.parent())
            .flat_map(|folder| folder.ancestors().take(2))
            .map(Path::to_path_buf)
            .collect();
        let named = lines.iter().flatten().map(Path::new);
        folders.extend(
            named
                .filter(|word| word.is_absolute() && word.parent().is_some() && word.is_dir())
                .map(Path::to_path_buf),
        );
        for line in &lines {
            self.add_the_started(line);
            for word in line {
                self.files.extend(file_named(word, &folders));
            }
        }
        self.files.truncate(MOST_FILES);
    }

    fn add_the_started(&mut self, line: &[String]) {
        let mut words = line.iter().skip_while(|word| *word != "exec").skip(1);
        while let Some(word) = words.next() {
            if word == "-a" {
                _ = words.next();
            } else if !word.starts_with('-') && !word.contains('=') {
                let is_a_name = word.starts_with(char::is_alphabetic) && !word.contains(['/', '$']);
                if is_a_name && !OF_THE_SHELL.contains(&word.as_str()) {
                    _ = self.names.insert(word.clone());
                }
                return;
            }
        }
    }
}

fn file_named(word: &str, folders: &[PathBuf]) -> Option<PathBuf> {
    let is_wanted = |path: &PathBuf| {
        path.is_file()
            && !OF_THE_SHELL.contains(&name_of(path).as_str())
            && !OF_THE_MOMENT.iter().any(|folder| path.starts_with(folder))
    };
    if let Some(rest) = behind_a_variable(word) {
        let places = folders.iter().map(|folder| folder.join(&rest));
        return places.into_iter().find(is_wanted);
    }
    let path = PathBuf::from(word);
    (path.is_absolute() && is_wanted(&path)).then_some(path)
}

fn with_values(word: &str, set: &BTreeMap<String, String>) -> String {
    let is_in_a_name = |sign: char| sign.is_ascii_alphanumeric() || sign == '_';
    let mut whole = String::with_capacity(word.len());
    let mut rest = word;
    while let Some((before, after)) = rest.split_once('$') {
        whole.push_str(before);
        let bare = after.trim_start_matches(is_in_a_name);
        let (name, behind) = after
            .strip_prefix('{')
            .and_then(|inside| inside.split_once('}'))
            .unwrap_or_else(|| (after.strip_suffix(bare).unwrap_or_default(), bare));
        if let Some(value) = set.get(name).filter(|value| !value.contains('$')) {
            whole.push_str(value);
            rest = behind;
        } else {
            whole.push('$');
            rest = after;
        }
    }
    whole + rest
}

fn behind_a_variable(word: &str) -> Option<String> {
    let is_in_a_name = |sign: char| sign.is_ascii_alphanumeric() || sign == '_';
    let rest = if let Some(rest) = word.strip_prefix("%~dp0") {
        rest
    } else if let Some(rest) = word.strip_prefix('%') {
        rest.split_once('%')?.1
    } else if let Some(rest) = word.strip_prefix("${") {
        rest.split_once('}')?.1
    } else {
        let rest = word.strip_prefix('$')?.trim_start_matches(is_in_a_name);
        rest.starts_with('/').then_some(rest)?
    };
    let rest = rest.trim_start_matches(['/', '\\']);
    let is_a_path = !rest.is_empty() && !rest.contains(['$', '%', '*']);
    is_a_path.then(|| {
        if cfg!(windows) {
            rest.replace('/', "\\")
        } else {
            rest.to_owned()
        }
    })
}

fn words(line: &str, is_batch: bool) -> Vec<String> {
    let line = if is_batch {
        line.trim_start().trim_start_matches('@')
    } else {
        line
    };
    let mut words = vec![String::new()];
    let mut inner = Vec::new();
    let mut quote = None;
    let mut signs = line.chars().peekable();
    while let Some(sign) = signs.next() {
        let Some(word) = words.last_mut() else {
            break;
        };
        match (quote, sign) {
            (Some(open), _) if sign == open => quote = None,
            (None, '"') => quote = Some('"'),
            (None, '\'') if !is_batch => quote = Some('\''),
            (None | Some('"'), '$') if !is_batch && signs.peek() == Some(&'(') => {
                inner.push(inside(&mut signs.by_ref().skip(1)));
                word.push_str("$of_a_command");
            }
            (None | Some('"'), '`') if !is_batch => {
                inner.push(signs.by_ref().take_while(|sign| *sign != '`').collect());
                word.push_str("$of_a_command");
            }
            (None | Some('"'), '\\') if !is_batch => word.extend(signs.next()),
            (None, _) if sign.is_whitespace() || ";|&()<>=,".contains(sign) => {
                words.push(String::new());
            }
            _ => word.push(sign),
        }
    }
    words.retain(|word| !word.is_empty());
    words.extend(
        inner
            .iter()
            .flat_map(|line: &String| self::words(line, is_batch)),
    );
    words
}

fn inside(signs: &mut impl Iterator<Item = char>) -> String {
    let mut open = 1_usize;
    signs
        .take_while(|sign| {
            match sign {
                '(' => open += 1,
                ')' => open -= 1,
                _ => {}
            }
            open > 0
        })
        .collect()
}

#[cfg(test)]
mod tests;
