use crate::lint::names;
use std::collections::BTreeSet;

use super::super::super::reader::is_sum;
use super::super::super::shell::Shell;
use super::super::super::words::gap;
use super::{Arg, Posix, Simple, UNKNOWN};
use crate::ast::{ArithmExpr, Command, LetClause, Stmt, Word, WordPart};

const SET_FLAGS: &str = "abCefhmnouvx";

fn builtin_flags(name: &str, shell: Shell) -> Option<&'static str> {
    let sh = shell == Shell::Sh;
    Some(match name {
        "cd" => "LP",
        "export" | "readonly" => "p",
        "hash" => {
            if sh {
                "r"
            } else {
                "rv"
            }
        }
        "jobs" => "lp",
        "printf" | "trap" | "wait" => "",
        "read" => {
            if sh {
                "r"
            } else {
                "rp"
            }
        }
        "type" => {
            if shell == Shell::Busybox {
                "p"
            } else {
                ""
            }
        }
        "ulimit" => {
            if sh {
                "acdfnstvHS"
            } else {
                "acdflmnprstvwHS"
            }
        }
        "umask" => "S",
        "unset" => "fv",
        _ => return None,
    })
}

const fn quoted_part(word: &Word) -> Option<&WordPart> {
    match word.parts.as_slice() {
        [part @ (WordPart::Double(_) | WordPart::Single(_))] => Some(part),
        _ => None,
    }
}

pub(super) fn base_name(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

pub(super) fn let_span<'c>(
    stmt: &Stmt,
    cmd: &'c LetClause,
    src: &str,
) -> ((usize, usize), Option<&'c WordPart>) {
    let quoted = cmd.exprs.last().and_then(|expr| match expr {
        ArithmExpr::Word(word) => quoted_part(word),
        _ => None,
    });
    let mut start = cmd.let_pos.offset() as usize;
    let mut stop = cmd
        .exprs
        .last()
        .map_or(start + 3, |expr| expr.end().offset() as usize);
    let spaces = if cmd.exprs.is_empty() {
        0
    } else {
        gap(src, stop)
    };
    let after = src.get(stop + spaces..).unwrap_or_default();
    let open = quoted.is_none()
        && cmd.exprs.last().is_some_and(|expr| {
            let from = expr.pos().offset() as usize;
            !is_sum(src.get(from..stop).unwrap_or_default())
        });
    let last = quoted.filter(|_| spaces == 0);
    if last.is_some() {
        stop -= 1;
    } else if !open && !after.starts_with('#') {
        stop += spaces;
    }
    for redir in &stmt.redirs {
        stop = redir.word.end().offset() as usize;
        start = start.min(redir.pos().offset() as usize);
    }
    ((start, stop), last)
}

impl Posix<'_, '_, '_> {
    pub(super) fn command(&mut self, stmt: &Stmt) {
        if let Some(Command::Let(cmd)) = &stmt.cmd {
            self.let_command(stmt, cmd);
            return;
        }
        let Some(simple) = Simple::new(stmt, self.tree.src) else {
            return;
        };
        let Some(name) = simple.name() else {
            return;
        };
        if name == "[["
            && let Some(close) = simple
                .args()
                .first()
                .filter(|arg| arg.shape.starts_with(']'))
        {
            let span = (simple.span().0, close.span().1);
            self.not_busybox(3010, span, "POSIX sh has no `[[ ]]`. Use `[ ]`.");
        }
        match base_name(name) {
            "echo" => self.echo(simple.args()),
            "set" => self.set(simple.args()),
            _ => {}
        }
        match name {
            "exec" => {
                if let Some(flag) = simple.args().first()
                    && flag.shape.starts_with('-')
                {
                    self.all(3038, flag.span(), "POSIX sh has no flags for `exec`.");
                }
            }
            "printf" => self.printf(simple.args()),
            "read" => self.read(&simple),
            _ => {}
        }
        if let Some(allowed) = builtin_flags(name, self.shell) {
            self.flags(name, allowed, simple.args());
        }
        self.effective(&simple);
    }

    fn let_command(&mut self, stmt: &Stmt, cmd: &LetClause) {
        let (span, last) = let_span(stmt, cmd, self.tree.src);
        self.all(3039, span, "POSIX sh has no `let`. Use `$((..))`.");
        if let Some(part) = last {
            self.quoted_expression(part);
        }
    }

    fn quoted_expression(&mut self, part: &WordPart) {
        match part {
            WordPart::Double(double) => {
                for part in &double.parts {
                    if let WordPart::Lit(lit) = part {
                        self.expression_text(&lit.value, lit.pos.offset() as usize);
                    }
                }
            }
            WordPart::Single(single) => {
                self.expression_text(&single.value, single.left.offset() as usize + 1);
            }
            _ => {}
        }
    }

    fn effective(&mut self, simple: &Simple) {
        let span = simple.span();
        match simple.effective() {
            Some("local") => self.only_sh(3043, span, "POSIX sh has no `local`."),
            Some("source") => {
                self.not_busybox(3046, span, "POSIX sh has no `source`. Use `.`.");
                let resolved = simple.name() == Some("source")
                    && simple
                        .args()
                        .iter()
                        .any(|arg| self.lint.directives.resolves(arg.start));
                if resolved {
                    self.not_busybox(
                        3051,
                        span,
                        "Only some shells know `source`. Write `.` to read this file.",
                    );
                }
            }
            Some("let") if simple.name() != Some("builtin") => {
                self.all(3039, span, "POSIX sh has no `let`. Use `$((..))`.");
            }
            Some("trap") => self.signals(simple.args()),
            Some(name) if names::BASH_ONLY.contains(&name) => {
                self.all(3044, span, format!("POSIX sh has no `{name}`."));
            }
            _ => {}
        }
    }

    fn echo(&mut self, args: &[Arg]) {
        let Some(flag) = args.first() else {
            return;
        };
        let Some(letters) = flag.text.as_deref().and_then(|text| text.strip_prefix('-')) else {
            return;
        };
        if letters.is_empty() || !letters.chars().all(|c| matches!(c, 'n' | 'e' | 'E')) {
            return;
        }
        match self.shell {
            Shell::Sh => {
                self.only_sh(
                    3037,
                    flag.span(),
                    "POSIX sh does not define flags for `echo`.",
                );
            }
            Shell::Dash if letters != "n" => {
                self.all(3036, flag.span(), "dash has only `-n` for `echo`.");
            }
            Shell::Busybox if letters.contains('E') => {
                self.all(3036, flag.span(), "BusyBox has no `-E` for `echo`.");
            }
            _ => {}
        }
    }

    fn printf(&mut self, args: &[Arg]) {
        if let Some(format) = args.first()
            && format.shape.contains("%q")
        {
            self.all(3050, format.span(), "POSIX sh has no `%q`.");
        }
    }

    fn read(&mut self, simple: &Simple) {
        if simple.args().iter().all(|arg| arg.shape.starts_with('-'))
            && let Some(name) = simple.words.first()
        {
            let start = if simple.start > name.start {
                simple.start
            } else {
                name.start
            };
            self.all(
                3061,
                (start, name.stop),
                "POSIX `read` needs a variable name.",
            );
        }
    }

    fn flags(&mut self, name: &str, allowed: &str, args: &[Arg]) {
        for arg in args {
            let Some(letters) = arg.shape.strip_prefix('-') else {
                return;
            };
            if letters == "-" {
                return;
            }
            if letters.chars().any(|c| !allowed.contains(c)) {
                self.all(
                    3045,
                    arg.span(),
                    format!("POSIX sh does not define this flag for `{name}`."),
                );
                return;
            }
        }
    }

    fn set(&mut self, args: &[Arg]) {
        if self.shell != Shell::Sh {
            return;
        }
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let Some(text) = &arg.text else {
                return;
            };
            if matches!(text.as_str(), "-" | "--") {
                return;
            }
            if text.starts_with("--") {
                self.all(3042, arg.span(), "POSIX sh has no long flags for `set`.");
                continue;
            }
            let Some(letters) = text.strip_prefix(['-', '+']) else {
                return;
            };
            let unknown: BTreeSet<char> = letters
                .chars()
                .filter(|c| !SET_FLAGS.contains(*c))
                .collect();
            for letter in unknown {
                self.all(
                    3041,
                    arg.span(),
                    format!("POSIX sh does not define `{letter}` for `set`."),
                );
            }
            if letters.ends_with('o')
                && let Some(option) = args.next()
            {
                let Some(name) = &option.text else {
                    return;
                };
                if !names::SET_OPTIONS.contains(&name.as_str()) {
                    self.all(
                        3040,
                        option.span(),
                        format!("POSIX sh has no `set -o {name}`."),
                    );
                }
            }
        }
    }

    fn signals(&mut self, args: &[Arg]) {
        for arg in args.iter().skip(1) {
            if arg.shape.contains(UNKNOWN) {
                continue;
            }
            let upper = arg.shape.to_uppercase();
            if matches!(upper.as_str(), "ERR" | "DEBUG" | "RETURN") {
                self.all(3047, arg.span(), format!("POSIX sh cannot trap `{upper}`."));
            }
            if upper.starts_with("SIG") {
                self.not_busybox(
                    3048,
                    arg.span(),
                    "POSIX sh names signals without the `SIG` prefix.",
                );
            }
            if upper != arg.shape {
                self.only_sh(3049, arg.span(), "POSIX sh names signals in capitals.");
            }
        }
    }
}
