use std::borrow::Cow;

use rasp_shell::ast::{Assign, Command, Word, WordPart};

use crate::dialect::Dialect;
use crate::tree::{Id, Node, Role, Tree};
use crate::words;

#[derive(Debug, Clone)]
pub struct Arg<'a> {
    pub id: Id,
    pub word: Option<&'a Word>,
    pub assign: Option<&'a Assign>,
    pub literal: Option<Cow<'a, str>>,
}

impl Arg<'_> {
    #[must_use]
    pub fn is(&self, text: &str) -> bool {
        self.literal.as_deref() == Some(text)
    }

    #[must_use]
    pub fn starts_with(&self, text: &str) -> bool {
        self.word.is_some_and(|word| {
            self.literal.as_deref().map_or_else(
                || words::with_holes(word, '\0').starts_with(text),
                |literal| literal.starts_with(text),
            )
        })
    }
}

#[derive(Debug, Clone)]
pub struct Call<'a> {
    pub id: Id,
    pub stmt: Id,
    pub name: Cow<'a, str>,
    pub words: Vec<Arg<'a>>,
    pub at: usize,
    pub assigns: Vec<Id>,
}

#[derive(Debug, Clone)]
pub struct Flag<'c, 'a> {
    pub name: Cow<'c, str>,
    pub arg: &'c Arg<'a>,
    pub value: Option<&'c Arg<'a>>,
    pub joined: Option<&'c str>,
}

#[derive(Debug, Clone, Default)]
pub struct Parsed<'c, 'a> {
    pub flags: Vec<Flag<'c, 'a>>,
    pub operands: Vec<&'c Arg<'a>>,
    pub unknown: bool,
}

impl<'c, 'a> Parsed<'c, 'a> {
    #[must_use]
    pub fn has(&self, names: &[&str]) -> bool {
        self.flag(names).is_some()
    }

    #[must_use]
    pub fn flag(&self, names: &[&str]) -> Option<&Flag<'c, 'a>> {
        self.flags
            .iter()
            .find(|flag| names.contains(&flag.name.as_ref()))
    }
}

impl<'a> Call<'a> {
    pub(crate) fn of(tree: &Tree<'a>, id: Id) -> Option<Self> {
        let Some(Node::Command(command)) = tree.node(id) else {
            return None;
        };
        let stmt = tree.parent(id)?;
        let mut assigns = Vec::new();
        let mut found = Vec::new();
        match command {
            Command::Call(call) if !call.args.is_empty() => {}
            Command::Decl(clause) => found.push(Arg {
                id,
                word: None,
                assign: None,
                literal: Some(Cow::Borrowed(words::name(&clause.variant))),
            }),
            _ => return None,
        }
        for child in tree.children(id) {
            match (tree.role(child), tree.node(child)) {
                (Role::Assign, _) => assigns.push(child),
                (Role::Arg(_), Some(Node::Word(word))) => found.push(Arg {
                    id: child,
                    word: Some(word),
                    assign: None,
                    literal: words::literal(word),
                }),
                (Role::DeclArg(_), Some(Node::Assign(assign))) => {
                    found.push(declared(tree, child, assign));
                }
                _ => {}
            }
        }
        let at = inner(&found);
        let name = found.get(at)?.literal.clone().unwrap_or_default();
        Some(Self {
            id,
            stmt,
            name,
            words: found,
            at,
            assigns,
        })
    }

    #[must_use]
    pub fn args(&self) -> &[Arg<'a>] {
        self.words.get(self.at + 1..).unwrap_or_default()
    }

    #[must_use]
    pub fn command(&self) -> Option<&Arg<'a>> {
        self.words.get(self.at)
    }

    #[must_use]
    pub fn starts_with(&self, name: &str) -> bool {
        self.words.first().is_some_and(|word| word.is(name))
    }

    #[must_use]
    pub fn is(&self, names: &[&str]) -> bool {
        names.contains(&self.name.as_ref())
    }

    #[must_use]
    pub fn runs(&self, names: &[&str]) -> bool {
        self.at == 0 && names.contains(&base(&self.name))
    }

    #[must_use]
    pub fn is_plain(&self) -> bool {
        self.at == 0
            && self
                .command()
                .and_then(|arg| arg.word)
                .is_none_or(words::is_plain)
    }

    #[must_use]
    pub fn known(&self) -> Option<&'static Known> {
        known(base(&self.name))
    }

    #[must_use]
    pub fn parsed(&self) -> Parsed<'_, 'a> {
        self.known().map_or_else(
            || self.with_options("", &[]),
            |known| self.with_options(known.short, known.long),
        )
    }

    #[must_use]
    pub fn with_options<'c>(&'c self, short: &str, long: &[&str]) -> Parsed<'c, 'a> {
        let stops = short.starts_with('+');
        let mut parsed = Parsed::default();
        let mut args = self.args().iter();
        while let Some(arg) = args.next() {
            let Some(text) = arg.literal.as_deref().filter(|_| arg.word.is_some()) else {
                parsed.unknown |= arg.starts_with("-") || arg.is_split();
                parsed.operands.push(arg);
                if stops {
                    parsed.operands.extend(args.by_ref());
                }
                continue;
            };
            if text == "--" {
                parsed.operands.extend(args.by_ref());
            } else if let Some(name) = text.strip_prefix("--") {
                let (name, joined) = match name.split_once('=') {
                    Some((name, value)) => (name, Some(value)),
                    None => (name, None),
                };
                let wants = joined.is_none()
                    && long
                        .iter()
                        .any(|known| known.strip_suffix('=') == Some(name));
                parsed.flags.push(Flag {
                    name: Cow::Borrowed(name),
                    arg,
                    value: if wants { args.next() } else { None },
                    joined,
                });
            } else if text.len() > 1 && text.starts_with('-') {
                cluster(arg, text, short, &mut args, &mut parsed);
            } else {
                parsed.operands.push(arg);
                if stops {
                    parsed.operands.extend(args.by_ref());
                }
            }
        }
        parsed
    }
}

fn cluster<'c, 'a>(
    arg: &'c Arg<'a>,
    text: &'c str,
    short: &str,
    args: &mut std::slice::Iter<'c, Arg<'a>>,
    parsed: &mut Parsed<'c, 'a>,
) {
    for (at, letter) in text.char_indices().skip(1) {
        let after = at + letter.len_utf8();
        let wants = short
            .split_once(letter)
            .is_some_and(|(_, rest)| rest.starts_with(':'));
        let name = Cow::Borrowed(text.get(at..after).unwrap_or_default());
        if !wants {
            parsed.flags.push(Flag {
                name,
                arg,
                value: None,
                joined: None,
            });
            continue;
        }
        let joined = text.get(after..).filter(|rest| !rest.is_empty());
        parsed.flags.push(Flag {
            name,
            arg,
            value: if joined.is_none() { args.next() } else { None },
            joined,
        });
        return;
    }
}

impl Arg<'_> {
    #[must_use]
    pub fn is_split(&self) -> bool {
        self.word.is_some_and(|word| {
            word.parts
                .iter()
                .any(|part| matches!(part, WordPart::Param(_) | WordPart::Cmd(_)))
        })
    }
}

fn declared<'a>(tree: &Tree<'a>, id: Id, assign: &'a Assign) -> Arg<'a> {
    if assign.naked && assign.name.is_none() {
        let word = tree.children(id).find(|id| tree.role(*id) == Role::Value);
        return Arg {
            id: word.unwrap_or(id),
            word: assign.value.as_ref(),
            assign: None,
            literal: assign.value.as_ref().and_then(words::literal),
        };
    }
    Arg {
        id,
        word: None,
        assign: Some(assign),
        literal: None,
    }
}

fn base(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

fn inner(found: &[Arg<'_>]) -> usize {
    let is = |at: usize, name| found.get(at).is_some_and(|arg| arg.is(name));
    let next = if is(0, "exec") && is(1, "-a") {
        3
    } else if ["command", "builtin", "exec", "busybox", "run"]
        .iter()
        .any(|name| is(0, name))
    {
        1
    } else {
        return 0;
    };
    let runs = found.get(next).is_some_and(|arg| {
        arg.literal
            .as_deref()
            .is_none_or(|name| !name.starts_with('-'))
    });
    if runs { next } else { 0 }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Special,
    Builtin,
    Declares,
    Utility,
}

#[derive(Debug, Clone, Copy)]
pub struct Known {
    pub name: &'static str,
    pub kind: Kind,
    pub shells: &'static [Dialect],
    pub short: &'static str,
    pub long: &'static [&'static str],
}

use Dialect::{Bash, Busybox, Dash, Ksh, Sh};
use Kind::{Builtin, Declares, Special, Utility};

const ALL: &[Dialect] = &[Sh, Bash, Dash, Ksh, Busybox];
const NOT_SH: &[Dialect] = &[Bash, Dash, Ksh, Busybox];
const BASH: &[Dialect] = &[Bash];
const BASH_KSH: &[Dialect] = &[Bash, Ksh];
const KSH: &[Dialect] = &[Ksh];

const fn row(
    name: &'static str,
    kind: Kind,
    shells: &'static [Dialect],
    short: &'static str,
    long: &'static [&'static str],
) -> Known {
    Known {
        name,
        kind,
        shells,
        short,
        long,
    }
}

pub const KNOWN: &[Known] = &[
    row(".", Special, ALL, "+", &[]),
    row(":", Special, ALL, "+", &[]),
    row("[", Builtin, ALL, "+", &[]),
    row("alias", Builtin, ALL, "p", &[]),
    row(
        "awk",
        Utility,
        ALL,
        "+F:f:v:",
        &["file=", "assign=", "field-separator="],
    ),
    row(
        "basename",
        Utility,
        ALL,
        "as:z",
        &["multiple", "suffix=", "zero"],
    ),
    row("bg", Builtin, ALL, "+", &[]),
    row("bind", Builtin, BASH, "lpsvPSVXm:f:q:u:r:x:", &[]),
    row("break", Special, ALL, "+", &[]),
    row("builtin", Builtin, BASH_KSH, "+", &[]),
    row("caller", Builtin, BASH, "+", &[]),
    row("cat", Utility, ALL, "AbeEnstTuv", &[]),
    row("cd", Builtin, ALL, "+LPe@", &[]),
    row("chmod", Utility, ALL, "cfvR", &["reference="]),
    row("chown", Utility, ALL, "cfvhRHLP", &["from=", "reference="]),
    row("command", Builtin, ALL, "+pvV", &[]),
    row(
        "compgen",
        Builtin,
        BASH,
        "abcdefgjksuvo:A:G:W:F:C:X:P:S:V:",
        &[],
    ),
    row(
        "complete",
        Builtin,
        BASH,
        "abcdefgjksuvprDEIo:A:G:W:F:C:X:P:S:",
        &[],
    ),
    row("compopt", Builtin, BASH, "o:DEI", &[]),
    row("continue", Special, ALL, "+", &[]),
    row(
        "cp",
        Utility,
        ALL,
        "abdfiHlLnPpRrst:S:TuvxZ",
        &["suffix=", "target-directory="],
    ),
    row(
        "cut",
        Utility,
        ALL,
        "b:c:d:f:nsz",
        &[
            "bytes=",
            "characters=",
            "delimiter=",
            "fields=",
            "output-delimiter=",
        ],
    ),
    row(
        "date",
        Utility,
        ALL,
        "d:f:I::r:Rs:u",
        &["date=", "file=", "reference=", "set="],
    ),
    row("declare", Declares, BASH, "+aAfFgiIlnrtuxp", &[]),
    row("dirs", Builtin, BASH, "clpv", &[]),
    row("disown", Builtin, BASH_KSH, "arh", &[]),
    row("echo", Builtin, ALL, "+neE", &[]),
    row("enable", Builtin, BASH, "adnpsf:", &[]),
    row(
        "env",
        Utility,
        ALL,
        "+iu:C:S:0v",
        &["unset=", "chdir=", "split-string="],
    ),
    row("eval", Special, ALL, "+", &[]),
    row("exec", Special, ALL, "+cla:", &[]),
    row("exit", Special, ALL, "+", &[]),
    row("export", Declares, ALL, "+fnp", &[]),
    row("expr", Utility, ALL, "+", &[]),
    row("false", Builtin, ALL, "+", &[]),
    row("fc", Builtin, BASH_KSH, "e:lnrs", &[]),
    row("fg", Builtin, ALL, "+", &[]),
    row("find", Utility, ALL, "+", &[]),
    row("getopts", Builtin, ALL, "+", &[]),
    row(
        "grep",
        Utility,
        ALL,
        "A:abB:cC:d:D:e:EFf:GhHiIlLm:noPqrRsTuUvVwxyzZ",
        &[
            "regexp=",
            "file=",
            "max-count=",
            "label=",
            "after-context=",
            "before-context=",
            "context=",
            "binary-files=",
            "devices=",
            "directories=",
            "exclude=",
            "exclude-from=",
            "exclude-dir=",
            "include=",
        ],
    ),
    row(
        "egrep",
        Utility,
        ALL,
        "A:abB:cC:d:D:e:EFf:GhHiIlLm:noPqrRsTuUvVwxyzZ",
        &["regexp=", "file="],
    ),
    row(
        "fgrep",
        Utility,
        ALL,
        "A:abB:cC:d:D:e:EFf:GhHiIlLm:noPqrRsTuUvVwxyzZ",
        &["regexp=", "file="],
    ),
    row("hash", Builtin, ALL, "dlrp:t", &[]),
    row("head", Utility, ALL, "c:n:qvz", &["bytes=", "lines="]),
    row("help", Builtin, BASH, "dms", &[]),
    row("history", Builtin, BASH, "canrwpsd:", &[]),
    row("jobs", Builtin, ALL, "lnprsx", &[]),
    row("kill", Builtin, ALL, "+ls:n:L", &[]),
    row("let", Builtin, BASH_KSH, "+", &[]),
    row(
        "ln",
        Utility,
        ALL,
        "bdfiLnPrsS:t:Tv",
        &["suffix=", "target-directory="],
    ),
    row("local", Declares, NOT_SH, "+aAfFgiIlnrtuxp", &[]),
    row("logout", Builtin, BASH, "+", &[]),
    row(
        "ls",
        Utility,
        ALL,
        "aAbBcCdDfFgGhHiI:klLmnNopqQrRsStT:uUvw:xXZ1",
        &["ignore=", "tabsize=", "width="],
    ),
    row("mapfile", Builtin, BASH, "+d:n:O:s:tu:C:c:", &[]),
    row("mkdir", Utility, ALL, "m:pvZ", &["mode="]),
    row("mktemp", Utility, ALL, "dqup:t", &["suffix="]),
    row(
        "mv",
        Utility,
        ALL,
        "bfinS:t:TuvZ",
        &["suffix=", "target-directory="],
    ),
    row("nameref", Declares, KSH, "+", &[]),
    row("popd", Builtin, BASH, "+n", &[]),
    row("print", Builtin, KSH, "+enprsf:u:R", &[]),
    row("printf", Builtin, ALL, "+v:", &[]),
    row(
        "ps",
        Utility,
        ALL,
        "aAdefFjlLmMTvVwyZC:G:g:O:o:p:q:s:t:U:u:",
        &["format=", "pid=", "user=", "group=", "sort="],
    ),
    row("pushd", Builtin, BASH, "+n", &[]),
    row("pwd", Builtin, ALL, "+LP", &[]),
    row("read", Builtin, ALL, "+a:A:d:ei:n:N:p:rst:u:", &[]),
    row("readarray", Builtin, BASH, "+d:n:O:s:tu:C:c:", &[]),
    row("readonly", Declares, ALL, "+aAfp", &[]),
    row("return", Special, ALL, "+", &[]),
    row("rm", Utility, ALL, "dfiIrRv", &[]),
    row("rmdir", Utility, ALL, "pv", &[]),
    row(
        "sed",
        Utility,
        ALL,
        "bEe:f:i::l:nrsuz",
        &["expression=", "file=", "line-length="],
    ),
    row("set", Special, ALL, "+abefhkmnptuvxBCEHPTo:", &[]),
    row("shift", Special, ALL, "+", &[]),
    row("shopt", Builtin, BASH, "+opqsu", &[]),
    row("sleep", Utility, ALL, "+", &[]),
    row(
        "sort",
        Utility,
        ALL,
        "bcCdfghik:mMno:rRsS:t:T:uVz",
        &[
            "key=",
            "output=",
            "field-separator=",
            "parallel=",
            "buffer-size=",
            "temporary-directory=",
        ],
    ),
    row("source", Builtin, NOT_SH, "+p:", &[]),
    row(
        "sudo",
        Utility,
        ALL,
        "+AbBC:D:Eeg:Hh:iKklnPp:R:r:ST:t:U:u:Vvs",
        &[
            "user=",
            "group=",
            "host=",
            "prompt=",
            "chdir=",
            "chroot=",
            "close-from=",
        ],
    ),
    row("suspend", Builtin, BASH, "+f", &[]),
    row(
        "tail",
        Utility,
        ALL,
        "c:fFn:qs:vz",
        &["bytes=", "lines=", "pid=", "sleep-interval="],
    ),
    row("tar", Utility, ALL, "+", &[]),
    row("tee", Utility, ALL, "aip", &[]),
    row("test", Builtin, ALL, "+", &[]),
    row("times", Special, ALL, "+", &[]),
    row(
        "touch",
        Utility,
        ALL,
        "acd:fhmr:t:",
        &["date=", "reference=", "time="],
    ),
    row("tr", Utility, ALL, "+cCdst", &[]),
    row("trap", Special, ALL, "+lpP", &[]),
    row("true", Builtin, ALL, "+", &[]),
    row("type", Builtin, ALL, "+afptP", &[]),
    row(
        "typeset",
        Declares,
        BASH_KSH,
        "+aAbC:E:F:gHiIlL:nprR:stT:uxX:Z:",
        &[],
    ),
    row("ulimit", Builtin, ALL, "+HSabcdefiklmnpqrstuvxPRT", &[]),
    row("umask", Builtin, ALL, "+pS", &[]),
    row("unalias", Builtin, ALL, "+a", &[]),
    row(
        "uniq",
        Utility,
        ALL,
        "cdDf:is:uw:z",
        &["skip-fields=", "skip-chars=", "check-chars="],
    ),
    row("unset", Special, ALL, "+fvn", &[]),
    row("wait", Builtin, ALL, "+fnp:", &[]),
    row("wc", Utility, ALL, "cmlLw", &["files0-from="]),
    row("whence", Builtin, KSH, "+afpqv", &[]),
    row("which", Utility, ALL, "as", &[]),
    row(
        "xargs",
        Utility,
        ALL,
        "+0a:d:E:e::I:i::L:l::n:oprP:R:s:tx",
        &[
            "arg-file=",
            "delimiter=",
            "max-lines=",
            "max-args=",
            "max-procs=",
            "max-chars=",
            "replace",
        ],
    ),
];

#[must_use]
pub fn known(name: &str) -> Option<&'static Known> {
    KNOWN.iter().find(|known| known.name == name)
}

#[cfg(test)]
mod tests {
    use crate::testing::with_script;

    #[test]
    fn a_command_is_found_behind_its_wrappers() {
        for (text, name) in [
            ("/bin/read x", "/bin/read"),
            ("command read x", "read"),
            ("command command read x", "command"),
            ("run read x", "read"),
            ("run -1 read x", "run"),
            ("exec -a foo read x", "read"),
            ("command -v read", "command"),
            ("sudo read x", "sudo"),
            ("\\r'ea'd x", "read"),
            ("$x read", ""),
            ("builtin local x=1", "local"),
            ("export x=1", "export"),
        ] {
            with_script("bash", text, |script| {
                assert_eq!(script.calls[0].name, name, "{text}");
            });
        }
    }

    #[test]
    fn options_take_their_values() {
        with_script("bash", "read -rp 'a b' -u3 -- -x \"$y\"", |script| {
            let parsed = script.calls[0].parsed();
            let names: Vec<&str> = parsed.flags.iter().map(|flag| &*flag.name).collect();
            assert_eq!(names, ["r", "p", "u"]);
            assert!(parsed.flag(&["p"]).unwrap().value.unwrap().is("a b"));
            assert_eq!(parsed.flag(&["u"]).unwrap().joined, Some("3"));
            assert_eq!(parsed.operands.len(), 2);
        });
        with_script("bash", "grep --regexp=a --file b c -i", |script| {
            let parsed = script.calls[0].parsed();
            assert_eq!(parsed.flags.len(), 3);
            assert_eq!(parsed.operands.len(), 1);
        });
    }
}
