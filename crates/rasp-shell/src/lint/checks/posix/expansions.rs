use super::super::super::shell::Shell;
use super::super::super::tree::Id;
use super::super::super::words::param_name;
use super::Posix;
use crate::ast::{ArithmExpr, CmdSubst, Command, ParamExp, SubstForm, Word, WordPart};
use crate::token::Token;
use crate::walk::Node;

const SPECIAL: &[&str] = &[
    "BASH",
    "BASHOPTS",
    "BASHPID",
    "BASH_ALIASES",
    "BASH_ARGC",
    "BASH_ARGV",
    "BASH_ARGV0",
    "BASH_CMDS",
    "BASH_COMMAND",
    "BASH_EXECUTION_STRING",
    "BASH_LINENO",
    "BASH_LOADABLES_PATH",
    "BASH_MONOSECONDS",
    "BASH_REMATCH",
    "BASH_SOURCE",
    "BASH_SUBSHELL",
    "BASH_VERSINFO",
    "COMP_CWORD",
    "COMP_KEY",
    "COMP_LINE",
    "COMP_POINT",
    "COMP_TYPE",
    "COMP_WORDBREAKS",
    "COMP_WORDS",
    "COPROC",
    "DIRSTACK",
    "EPOCHREALTIME",
    "EPOCHSECONDS",
    "EUID",
    "FUNCNAME",
    "GROUPS",
    "HISTCMD",
    "HOSTNAME",
    "HOSTTYPE",
    "MACHTYPE",
    "MAPFILE",
    "OSTYPE",
    "PIPESTATUS",
    "RANDOM",
    "SECONDS",
    "SHELLOPTS",
    "SHLVL",
    "SRANDOM",
    "UID",
];

const ALWAYS_SPECIAL: &[&str] = &[
    "BASH_MONOSECONDS",
    "EPOCHREALTIME",
    "EPOCHSECONDS",
    "RANDOM",
    "SECONDS",
    "SRANDOM",
];

struct Braced<'s> {
    all: bool,
    after: &'s str,
    rest: &'s str,
}

fn name_len(text: &str) -> usize {
    text.find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .unwrap_or(text.len())
}

fn braced(text: &str) -> Option<Braced<'_>> {
    let all = text.starts_with(['@', '*']);
    let len = if all { 1 } else { name_len(text) };
    let after = text.get(len..)?;
    if len == 0 {
        return None;
    }
    let line = after.split('\n').next().unwrap_or_default();
    let rest = if !all && after.starts_with('[') {
        after
            .get(line.rfind(']').map_or(0, |at| at + 1)..)
            .unwrap_or_default()
    } else {
        after
    };
    Some(Braced { all, after, rest })
}

fn indexed_then(after: &str, wanted: &[char]) -> bool {
    let line = after.split('\n').next().unwrap_or_default();
    after.starts_with('[')
        && line
            .char_indices()
            .filter(|(_, c)| *c == ']')
            .any(|(at, _)| {
                line.get(at + 1..)
                    .is_some_and(|rest| rest.starts_with(wanted))
            })
}

impl Posix<'_, '_, '_> {
    pub(super) fn part(&mut self, id: Id, part: &WordPart) {
        let span = self.tree.span(id);
        match part {
            WordPart::Param(param) => {
                if !(param.naked_index() && self.inside_expansion(id)) {
                    self.expansion(span, param);
                }
            }
            WordPart::Double(double) if double.dollar => {
                self.all(3004, span, "POSIX sh has no translated strings.");
            }
            WordPart::Arithm(arithm) if arithm.bracket => {
                self.all(3007, span, "POSIX sh has no `$[..]`. Use `$((..))`.");
            }
            WordPart::Proc(_) => {
                self.not_busybox(3001, span, "POSIX sh has no process substitution.");
            }
            WordPart::Cmd(cmd) => self.substitution(span, cmd),
            _ => {}
        }
    }

    fn substitution(&mut self, span: (usize, usize), cmd: &CmdSubst) {
        let [stmt] = cmd.stmts.as_slice() else {
            return;
        };
        if stmt.cmd.is_some() || stmt.negated || stmt.background || stmt.redirs.is_empty() {
            return;
        }
        match cmd.form {
            SubstForm::Parens => {
                self.all(3034, span, "POSIX sh has no `$(<file)`. Use `cat`.");
            }
            SubstForm::Backquotes => {
                self.all(
                    3035,
                    span,
                    "POSIX sh has no `<file` in backquotes. Use `cat`.",
                );
            }
            _ => {}
        }
    }

    fn special_name(&mut self, span: (usize, usize), name: &str) {
        let known = SPECIAL.binary_search(&name).is_ok()
            && (ALWAYS_SPECIAL.contains(&name) || !self.assigned.contains(name));
        if known || (name == "_" && self.shell == Shell::Sh && !self.assigned.contains(name)) {
            self.all(3028, span, format!("POSIX sh does not set `{name}`."));
        }
    }

    fn expansion(&mut self, span: (usize, usize), param: &ParamExp) {
        if let Some(name) = param_name(param) {
            self.special_name(span, name);
        }
        if param.short {
            return;
        }
        let text = self.text(span.0, span.1).replace("\\\n", "");
        let Some(text) = text
            .strip_prefix("${")
            .and_then(|text| text.strip_suffix('}'))
        else {
            return;
        };
        if let Some(name) = text.strip_prefix('!') {
            self.indirect(span, name);
        } else if text.starts_with("#@") || text.starts_with("#*") {
            self.positional_strings(span);
        } else if let Some(braced) = braced(&text.replace(['"', '\''], "")) {
            self.operators(span, &braced);
        }
    }

    fn positional_strings(&mut self, span: (usize, usize)) {
        self.not_busybox(
            3058,
            span,
            "POSIX sh does not define string operations on `$@` and `$*`.",
        );
    }

    fn indirect(&mut self, span: (usize, usize), text: &str) {
        let len = name_len(text);
        if len == 0 {
            return;
        }
        self.all(3053, span, "POSIX sh has no indirect expansion.");
        match text.get(len..).unwrap_or_default() {
            "[@]" | "[*]" => self.all(3055, span, "POSIX sh has no array keys."),
            "@" | "*" => self.all(3056, span, "POSIX sh cannot list names by prefix."),
            _ => {}
        }
    }

    fn operators(&mut self, span: (usize, usize), braced: &Braced<'_>) {
        if let Some(next) = braced
            .after
            .strip_prefix(':')
            .and_then(|rest| rest.chars().next())
            && !matches!(next, '-' | '=' | '?' | '+' | '\n')
        {
            self.not_busybox(3057, span, "POSIX sh has no substrings.");
        }
        if braced.all && braced.after.starts_with(['%', '#']) {
            self.positional_strings(span);
        }
        if braced.rest.is_empty() && braced.after.starts_with('[') {
            self.all(3054, span, "POSIX sh has no arrays.");
        }
        let then = |wanted: &[char]| {
            braced.after.starts_with(wanted) || (!braced.all && indexed_then(braced.after, wanted))
        };
        let (cases, replace) = (then(&['^', ',']), then(&['/']));
        if cases {
            self.all(3059, span, "POSIX sh cannot change the case of a value.");
        }
        if replace {
            self.not_busybox(3060, span, "POSIX sh cannot replace text in a value.");
        }
    }

    fn inside_expansion(&self, id: Id) -> bool {
        self.tree
            .ancestors(id)
            .find_map(|id| match self.tree.node(id) {
                Node::Part(WordPart::Param(param)) => Some(!param.naked_index()),
                Node::Part(WordPart::Arithm(_)) | Node::Command(_) | Node::Assign(_) => Some(false),
                _ => None,
            })
            .unwrap_or_default()
    }

    pub(super) fn arithmetic(&mut self, id: Id, expr: &ArithmExpr) {
        let found = match expr {
            ArithmExpr::Unary(unary) if matches!(unary.op, Token::AddAdd | Token::SubSub) => {
                let at = unary.op_pos.offset() as usize;
                Some((3018, (at, at + 2), "POSIX sh has no `++` and `--`."))
            }
            ArithmExpr::Binary(binary) if binary.op == Token::Power => {
                let from = binary.x.end().offset() as usize;
                self.text(from, binary.y.pos().offset() as usize)
                    .find("**")
                    .map(|at| (3019, (from + at, from + at + 2), "POSIX sh has no `**`."))
            }
            ArithmExpr::Word(word) => {
                if !self.inside_expansion(id) {
                    self.arithmetic_word(word);
                }
                return;
            }
            _ => None,
        };
        if let Some((code, span, message)) = found
            && !self.inside_expansion(id)
        {
            self.all(code, span, message);
        }
    }

    fn arithmetic_word(&mut self, word: &Word) {
        let Some(WordPart::Lit(lit)) = word.parts.first() else {
            return;
        };
        let span = (lit.pos.offset() as usize, lit.end.offset() as usize);
        if lit
            .value
            .split_once('#')
            .is_some_and(|(base, _)| !base.is_empty() && base.chars().all(|c| c.is_ascii_digit()))
        {
            self.all(3052, span, "POSIX sh has no `base#number`.");
        }
        if word.parts.len() == 1 {
            self.special_name(span, &lit.value);
        }
    }

    pub(super) fn expression_text(&mut self, text: &str, at: usize) {
        let mut from = 0;
        while let Some(rest) = text.get(from..).filter(|rest| !rest.is_empty()) {
            let start = at + from;
            let word = name_len(rest);
            if word == 0 {
                let len = rest.chars().next().map_or(1, char::len_utf8);
                if rest.starts_with("++") || rest.starts_with("--") {
                    self.all(3018, (start, start + 2), "POSIX sh has no `++` and `--`.");
                    from += 2;
                } else if rest.starts_with("**") {
                    if !rest.starts_with("**=") {
                        self.all(3019, (start, start + 2), "POSIX sh has no `**`.");
                    }
                    from += 2;
                } else {
                    from += len;
                }
                continue;
            }
            let name = rest.get(..word).unwrap_or_default();
            let digits = name_len(rest.get(word + 1..).unwrap_or_default());
            if name.chars().all(|c| c.is_ascii_digit())
                && rest.get(word..).is_some_and(|rest| rest.starts_with('#'))
            {
                from += word + 1 + digits;
                self.all(3052, (start, at + from), "POSIX sh has no `base#number`.");
            } else {
                self.special_name((start, start + word), name);
                from += word;
            }
        }
    }

    pub(super) fn compound(&mut self, id: Id, cmd: &Command) {
        let (start, stop) = self.tree.span(id);
        match cmd {
            Command::Coproc(_) => {
                self.all(
                    3032,
                    (start, self.after_spaces(stop)),
                    "POSIX sh has no coprocesses.",
                );
            }
            Command::Arithm(_) => {
                self.all(3006, (start, stop), "POSIX sh has no `((..))` command.");
            }
            Command::Test(_) => {
                let joined = self
                    .tree
                    .src
                    .get(start..stop)
                    .unwrap_or_default()
                    .ends_with('\n');
                let stop = stop - usize::from(joined);
                self.not_busybox(3010, (start, stop), "POSIX sh has no `[[ ]]`. Use `[ ]`.");
            }
            Command::For(cmd) => {
                if cmd.select {
                    self.all(3008, (start, start + 6), "POSIX sh has no `select`.");
                } else if matches!(cmd.header, crate::ast::Loop::CStyle(_)) {
                    self.all(3005, (start, start + 3), "POSIX sh has no `for ((..))`.");
                }
            }
            Command::Binary(cmd) if cmd.op == Token::OrAnd => {
                let at = cmd.op_pos.offset() as usize;
                self.all(3029, (at, at + 2), "POSIX sh has no `|&`. Use `2>&1 |`.");
            }
            Command::Func(func) => self.function(func, start),
            _ => {}
        }
    }
}
