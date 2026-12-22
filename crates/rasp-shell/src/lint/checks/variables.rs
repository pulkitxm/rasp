use std::collections::HashSet;

use super::super::vars::{Use, Vars, collect};
use super::super::words::is_name;
use super::wording::Enabled;
use super::{Lint, Severity};

const REST: &[&str] = &["REST", "rest"];

const KNOWN: &[&str] = &[
    "BASH",
    "BASHOPTS",
    "BASHPID",
    "BASH_ALIASES",
    "BASH_ARGC",
    "BASH_ARGV",
    "BASH_ARGV0",
    "BASH_CMDS",
    "BASH_COMMAND",
    "BASH_COMPAT",
    "BASH_ENV",
    "BASH_EXECUTION_STRING",
    "BASH_LINENO",
    "BASH_LOADABLES_PATH",
    "BASH_MONOSECONDS",
    "BASH_REMATCH",
    "BASH_SOURCE",
    "BASH_SUBSHELL",
    "BASH_TRAPSIG",
    "BASH_VERSINFO",
    "BASH_VERSION",
    "BASH_XTRACEFD",
    "CDPATH",
    "CHILD_MAX",
    "COLUMNS",
    "COMPREPLY",
    "COMP_CWORD",
    "COMP_KEY",
    "COMP_LINE",
    "COMP_POINT",
    "COMP_TYPE",
    "COMP_WORDBREAKS",
    "COMP_WORDS",
    "COPROC",
    "DIRSTACK",
    "DISPLAY",
    "EMACS",
    "ENV",
    "EPOCHREALTIME",
    "EPOCHSECONDS",
    "EUID",
    "EXECIGNORE",
    "FCEDIT",
    "FIGNORE",
    "FLAGS_ARGC",
    "FLAGS_ARGV",
    "FLAGS_ERROR",
    "FLAGS_FALSE",
    "FLAGS_HELP",
    "FLAGS_PARENT",
    "FLAGS_TRUE",
    "FLAGS_VERSION",
    "FUNCNAME",
    "FUNCNEST",
    "GLOBIGNORE",
    "GLOBSORT",
    "GROUPS",
    "HISTCMD",
    "HISTCONTROL",
    "HISTFILE",
    "HISTFILESIZE",
    "HISTIGNORE",
    "HISTSIZE",
    "HISTTIMEFORMAT",
    "HOME",
    "HOSTFILE",
    "HOSTNAME",
    "HOSTTYPE",
    "IFS",
    "IGNOREEOF",
    "INPUTRC",
    "INSIDE_EMACS",
    "KRB5CCNAME",
    "LANG",
    "LANGUAGE",
    "LC_ALL",
    "LC_COLLATE",
    "LC_CTYPE",
    "LC_MESSAGES",
    "LC_MONETARY",
    "LC_NUMERIC",
    "LC_TIME",
    "LD_LIBRARY_PATH",
    "LINENO",
    "LINES",
    "LOGNAME",
    "MACHTYPE",
    "MAIL",
    "MAILCHECK",
    "MAILPATH",
    "MAPFILE",
    "OLDPWD",
    "OPTARG",
    "OPTERR",
    "OPTIND",
    "OSTYPE",
    "PATH",
    "PIPESTATUS",
    "POSIXLY_CORRECT",
    "PPID",
    "PROMPT_COMMAND",
    "PROMPT_DIRTRIM",
    "PS0",
    "PS1",
    "PS2",
    "PS3",
    "PS4",
    "PWD",
    "RANDOM",
    "READLINE_ARGUMENT",
    "READLINE_LINE",
    "READLINE_MARK",
    "READLINE_POINT",
    "REPLY",
    "SECONDS",
    "SHELL",
    "SHELLOPTS",
    "SHLVL",
    "SRANDOM",
    "TERM",
    "TIMEFORMAT",
    "TMOUT",
    "TMPDIR",
    "TZ",
    "UID",
    "USER",
    "XAUTHORITY",
    "auto_resume",
    "flags_error",
    "flags_return",
    "histchars",
];

const UPPERCASE: &str = "check-unassigned-uppercase";

pub(super) fn run(lint: &mut Lint<'_, '_>) {
    let vars = collect(lint.tree);
    unused(lint, &vars);
    unassigned(lint, &vars);
    misspelled(lint, &vars);
    super::cases::options(lint, &vars);
    super::subshells::run(lint, &vars);
}

fn unused(lint: &mut Lint<'_, '_>, vars: &Vars<'_>) {
    if vars.exports {
        return;
    }
    let read: HashSet<&str> = vars.read.iter().map(|used| used.name.as_ref()).collect();
    let mut seen = HashSet::new();
    for Use { name, span, .. } in vars.assigned.iter().rev() {
        if name.starts_with('_')
            || KNOWN.contains(&name.as_ref())
            || REST.contains(&name.as_ref())
            || read.contains(name.as_ref())
            || vars.named.contains(name.as_ref())
            || !seen.insert(name.as_ref())
        {
            continue;
        }
        lint.span(
            2034,
            Severity::Warning,
            *span,
            format!("`{name}` is set but never read. Remove it, or export it if another program reads it."),
        );
    }
}

fn unassigned(lint: &mut Lint<'_, '_>, vars: &Vars<'_>) {
    let upper = Enabled::of(lint).has(UPPERCASE);
    let assigned: HashSet<&str> = vars
        .assigned
        .iter()
        .map(|used| used.name.as_ref())
        .collect();
    let mut seen = HashSet::new();
    for Use {
        name, span, safe, ..
    } in &vars.read
    {
        let name = name.as_ref();
        if assigned.contains(name)
            || vars.guarded.contains(name)
            || KNOWN.contains(&name)
            || REST.contains(&name)
            || !(upper && is_name(name) && name != "_"
                || name.contains(|c: char| c.is_ascii_lowercase()))
            || !seen.insert(name)
            || *safe
        {
            continue;
        }
        lint.span(
            2154,
            Severity::Warning,
            *span,
            format!("`{name}` is read but never set."),
        );
    }
}

fn distance(a: &str, b: &str) -> usize {
    if a.eq_ignore_ascii_case(b) {
        return 1;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (at, a) in a.bytes().enumerate() {
        let mut corner = at;
        let mut left = at + 1;
        for (b, cell) in b.bytes().zip(row.iter_mut().skip(1)) {
            let best = (corner + usize::from(a != b)).min(left + 1).min(*cell + 1);
            corner = std::mem::replace(cell, best);
            left = best;
        }
        if let Some(first) = row.first_mut() {
            *first = at + 1;
        }
    }
    row.last().copied().unwrap_or_default()
}

fn misspelled(lint: &mut Lint<'_, '_>, vars: &Vars<'_>) {
    let assigned: HashSet<&str> = vars
        .assigned
        .iter()
        .map(|used| used.name.as_ref())
        .collect();
    let guarded = vars.guarded.iter().map(AsRef::as_ref);
    let mut candidates: Vec<&str> = assigned.iter().copied().chain(guarded).collect();
    candidates.sort_unstable();
    candidates.dedup();
    let mut seen = HashSet::new();
    for Use {
        name, span, safe, ..
    } in &vars.read
    {
        let name = name.as_ref();
        if assigned.contains(name)
            || vars.guarded.contains(name)
            || KNOWN.contains(&name)
            || name.contains(|c: char| c.is_ascii_lowercase())
            || !seen.insert(name)
            || *safe
        {
            continue;
        }
        let near = candidates
            .iter()
            .filter(|other| other.len().abs_diff(name.len()) <= 2)
            .map(|other| (distance(name, other), *other))
            .min()
            .filter(|(distance, other)| *distance <= (other.len() >> 2).min(2));
        if let Some((_, near)) = near {
            lint.span(
                2153,
                Severity::Info,
                *span,
                format!("`{name}` is read but never set. Did you mean `{near}`?"),
            );
        }
    }
}
