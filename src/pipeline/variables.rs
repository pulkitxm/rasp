use std::collections::BTreeSet;
use std::sync::LazyLock;

use memchr::memmem::{self, Finder};

const ON_ANY_SYSTEM: [&str; 11] = [
    "APP_ENV",
    "ASPNETCORE_ENVIRONMENT",
    "BABEL_ENV",
    "CLASSPATH",
    "DJANGO_SETTINGS_MODULE",
    "DOTNET_ENVIRONMENT",
    "LC_NUMERIC",
    "LC_TIME",
    "MAKEFLAGS",
    "MIX_ENV",
    "SOURCE_DATE_EPOCH",
];
const OF_PERL: [&str; 2] = ["PERL5LIB", "PERL5OPT"];

const OF_THE_TERMINAL: [&str; 7] = [
    "COLORTERM",
    "COLUMNS",
    "FORCE_COLOR",
    "HOME",
    "LINES",
    "NO_COLOR",
    "TERM",
];
const OF_THE_SHELL: [&str; 5] = ["OLDPWD", "PATH", "PWD", "SHLVL", "_"];
const SET_BY_GIT: [&str; 14] = [
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_ASKPASS",
    "GIT_COMMON_DIR",
    "GIT_DIR",
    "GIT_EDITOR",
    "GIT_EXEC_PATH",
    "GIT_INDEX_FILE",
    "GIT_INTERNAL_SUPER_PREFIX",
    "GIT_OBJECT_DIRECTORY",
    "GIT_PAGER",
    "GIT_PREFIX",
    "GIT_QUARANTINE_PATH",
    "GIT_REFLOG_ACTION",
    "GIT_WORK_TREE",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Counts {
    Never,
    InTheCommand,
    WhereItIsNamed,
}

fn is_the_same(left: &str, right: &str) -> bool {
    if cfg!(windows) {
        left.eq_ignore_ascii_case(right)
    } else {
        left == right
    }
}

fn is_one_of(names: &[&str], name: &str) -> bool {
    names.iter().any(|own| is_the_same(own, name))
}

pub(super) fn counts(name: &str) -> Counts {
    if is_one_of(&OF_THE_SHELL, name) {
        return Counts::Never;
    }
    let is_of_this_run = is_one_of(&OF_THE_TERMINAL, name)
        || is_one_of(&SET_BY_GIT, name)
        || name.starts_with("RASP_");
    if is_of_this_run {
        Counts::InTheCommand
    } else {
        Counts::WhereItIsNamed
    }
}

pub(super) fn is_read_by_tools(name: &str) -> bool {
    is_one_of(&ON_ANY_SYSTEM, name) || is_one_of(&OF_PERL, name)
}

const fn is_in_a_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn name_at(text: &[u8]) -> Option<&str> {
    let end = text.iter().position(|byte| !is_in_a_name(*byte));
    let name = std::str::from_utf8(text.get(..end.unwrap_or(text.len()))?).ok()?;
    name.starts_with(|first: char| !first.is_ascii_digit())
        .then_some(name)
}

fn after_env<'a>(owner: &[u8], after: &'a [u8]) -> Option<&'a str> {
    let is_a_value = owner.ends_with(b"$") || owner.ends_with(b"${");
    let member = match after {
        [b':', member @ ..] if is_a_value => member,
        [b'.', member @ ..] if owner.ends_with(b"${") || owner.ends_with(b"Bun.") => member,
        _ => return None,
    };
    name_at(member)
}

fn is_named(after: &[u8]) -> bool {
    const BEFORE_A_NAME: [&[u8]; 6] = [b"[", b"(", b".get(", b".pop(", b".setdefault(", b"?.["];
    let member = after.strip_prefix(b"?").unwrap_or(after);
    let is_a_member = member
        .strip_prefix(b".")
        .and_then(<[u8]>::first)
        .is_some_and(u8::is_ascii_uppercase);
    is_a_member
        || BEFORE_A_NAME.iter().any(|start| {
            let inside = after.strip_prefix(*start).map(<[u8]>::trim_ascii_start);
            inside.is_some_and(|inside| inside.starts_with(b"\"") || inside.starts_with(b"'"))
        })
}

fn takes_all(owner: &[u8], after: &[u8]) -> bool {
    const WAYS: [(&[u8], &[u8]); 12] = [
        (b"", b"::vars"),
        (b"", b"VarOwned"),
        (b"Bun.", b""),
        (b"Platform.", b"ironment"),
        (b"fetch_", b""),
        (b"get", b"()"),
        (b"get_", b""),
        (b"import.meta.", b""),
        (b"os.", b"iron"),
        (b"process.", b""),
        (b"rocessInfo.", b"ironment"),
        (b"rocessInfo().", b"ironment"),
    ];
    WAYS.iter().any(|(known, next)| {
        let rest = after.strip_prefix(*next);
        owner.ends_with(known)
            && rest.is_some_and(|rest| {
                let is_longer = rest.first().is_some_and(|byte| is_in_a_name(*byte));
                let may_name = next.is_empty() || *next == b"iron";
                !(is_longer || may_name && is_named(rest))
            })
    })
}

fn is_imported_alone(text: &[u8]) -> bool {
    [
        "node:process\"",
        "node:process'",
        " \"process\"",
        " 'process'",
    ]
    .iter()
    .any(|module| memmem::find(text, module.as_bytes()).is_some())
}

fn in_capitals(text: &[u8]) -> impl Iterator<Item = &str> {
    text.split(|byte| !is_in_a_name(*byte))
        .filter(|word| {
            word.len() > 1
                && word.first().is_some_and(u8::is_ascii_uppercase)
                && !word.iter().any(u8::is_ascii_lowercase)
        })
        .filter_map(|word| std::str::from_utf8(word).ok())
}

pub(super) fn in_code<'a>(
    text: &'a [u8],
    name_around: impl Fn(&[u8], &'a [u8]) -> Option<&'a str>,
) -> Vec<&'a str> {
    let mut names = Vec::new();
    let mut reads_all = false;
    let mut is_read = false;
    for at in memchr::memchr2_iter(b'v', b'V', text) {
        let (Some(before), Some(after)) = (text.get(..at), text.get(at + 1..)) else {
            continue;
        };
        names.extend(name_around(before, after));
        let owner = before
            .split_last_chunk::<2>()
            .filter(|(_, last)| last.eq_ignore_ascii_case(b"en"));
        let Some((owner, _)) = owner else {
            continue;
        };
        is_read = true;
        names.extend(after_env(owner, after));
        reads_all = reads_all || takes_all(owner, after);
    }
    if reads_all || is_read && is_imported_alone(text) {
        names.extend(in_capitals(text));
    }
    names
}

pub(super) fn is_in_percent_signs(name: &str) -> bool {
    let end = name.rsplit_once('.').map_or("", |(_, end)| end);
    ["bat", "cmd", "htm", "html"]
        .iter()
        .any(|known| end.eq_ignore_ascii_case(known))
}

pub(super) fn in_percent_signs(text: &[u8]) -> impl Iterator<Item = &str> {
    memchr::memchr_iter(b'%', text).filter_map(|at| {
        let after = text.get(at + 1..)?;
        let name = name_at(after)?;
        let end = after.get(name.len())?;
        matches!(end, b'%' | b':').then_some(name)
    })
}

fn lists_all_in_a_script(text: &[u8]) -> bool {
    static STARTS: LazyLock<Finder<'_>> = LazyLock::new(|| Finder::new("env"));
    let is_listed = |at: usize| {
        let before = text.get(..at).unwrap_or_default();
        let before = before.strip_suffix(b"print").unwrap_or(before);
        let last = before.iter().rfind(|sign| !matches!(sign, b' ' | b'\t'));
        let is_a_command = last.is_none_or(|sign| b"\n;|&({`".contains(sign));
        let after = text.get(at + 3..).unwrap_or_default();
        let next = after.iter().find(|sign| !matches!(sign, b' ' | b'\t'));
        is_a_command && next.is_none_or(|sign| b"\n\r|>;)`&".contains(sign))
    };
    STARTS.find_iter(text).any(is_listed)
}

fn listed_in_a_script(text: &[u8]) -> impl Iterator<Item = &str> {
    let has_any = memmem::find(text, b"${!").is_some() || lists_all_in_a_script(text);
    has_any.then(|| in_capitals(text)).into_iter().flatten()
}

pub(super) fn in_scripts(text: &[u8]) -> impl Iterator<Item = &str> {
    static STARTS: LazyLock<[Finder<'_>; 4]> =
        LazyLock::new(|| ["${!", "${#", "printenv ", "-v "].map(Finder::new));
    let named = STARTS.iter().flat_map(|start| {
        start
            .find_iter(text)
            .filter_map(|at| name_at(text.get(at + start.needle().len()..)?.trim_ascii_start()))
    });
    let all: BTreeSet<&str> = named.chain(listed_in_a_script(text)).collect();
    all.into_iter()
}

#[cfg(test)]
mod tests;
