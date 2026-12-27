use std::collections::HashSet;
use std::ops::Range;

use super::text::Text;
use super::{Shell, Step, is_for_windows, stops_on_errors};

const CONDITIONS: [&str; 4] = ["ifeq", "ifneq", "ifdef", "ifndef"];
const BACKSLASH_IN_A_COMMENT: u32 = 1143;
const PREFIXES: [char; 3] = ['@', '-', '+'];
const BSD_DIRECTIVES: [&str; 15] = [
    "if", "ifdef", "ifndef", "ifmake", "ifnmake", "elif", "elifdef", "elifndef", "else", "endif",
    "for", "endfor", "info", "warning", "error",
];
const COMPOUND: [&str; 10] = [
    "if", "for", "while", "until", "case", "function", "[", "[[", "{", "!",
];

pub(super) fn steps(source: &str, is_included: bool) -> Vec<Step> {
    let mut reader = Reader {
        shell: Some(Shell::new("sh").by_default()),
        is_included,
        ..Reader::default()
    };
    let mut lines = Vec::new();
    let text = source.trim_start_matches('\u{feff}');
    let mut at = source.len() - text.len();
    for line in text.split_inclusive('\n') {
        lines.push((at, line));
        let whole = line.trim_end_matches(['\n', '\r']);
        let escapes = whole.len() - whole.trim_end_matches('\\').len();
        if escapes % 2 == 0 {
            reader.logical(&std::mem::take(&mut lines));
        }
        at += line.len();
    }
    reader.logical(&lines);
    reader.finish()
}

#[derive(Default)]
struct Reader {
    shell: Option<Shell>,
    conditions: Vec<Condition>,
    is_included: bool,
    other_shells: HashSet<String>,
    recipes: Vec<Recipe>,
    in_rule: bool,
    defines: usize,
    one_shell: bool,
}

struct Condition {
    is_windows: bool,
    in_rule: bool,
}

#[derive(Default)]
struct Recipe {
    targets: String,
    lines: Vec<Text>,
    is_conditional: bool,
}

impl Reader {
    fn logical(&mut self, lines: &[(usize, &str)]) {
        let Some((_, first)) = lines.first() else {
            return;
        };
        let word = first.split_ascii_whitespace().next().unwrap_or_default();
        let is_windows = first.to_ascii_lowercase().contains("windows");
        if self.defines > 0 {
            self.defines += usize::from(word == "define");
            self.defines -= usize::from(word == "endef");
        } else if first.starts_with('\t') && self.in_rule {
            if let Some(recipe) = self.recipes.last_mut()
                && !self.conditions.iter().any(|condition| condition.is_windows)
            {
                recipe.lines.push(command(lines));
            }
        } else if starts_define(first) {
            self.defines = 1;
            self.in_rule = false;
        } else if CONDITIONS.contains(&word) {
            self.conditions.push(Condition {
                is_windows,
                in_rule: self.in_rule,
            });
            if let Some(recipe) = self.recipes.last_mut().filter(|_| self.in_rule) {
                recipe.is_conditional = true;
            }
        } else if word == "endif" {
            let before = self.conditions.pop();
            self.in_rule |= before.is_some_and(|condition| condition.in_rule);
        } else if word == "else" {
            if let Some(last) = self.conditions.last_mut() {
                last.is_windows |= is_windows;
                self.in_rule = last.in_rule;
            }
        } else if !word.is_empty()
            && !word.starts_with(['#', '.'])
            && !matches!(word, "include" | "-include" | "sinclude")
        {
            self.statement(lines);
        } else if word.starts_with('.') && !is_bsd_directive(first) {
            self.special(lines);
        }
        if matches!(word, "include" | "-include" | "sinclude") && !first.starts_with('\t') {
            self.is_included = true;
            self.in_rule = false;
        }
        if first.starts_with('!') && self.defines == 0 {
            self.shell = None;
        }
    }

    fn special(&mut self, lines: &[(usize, &str)]) {
        let first = lines.first().map_or("", |(_, line)| line);
        self.one_shell |= first.starts_with(".ONESHELL");
        if first.starts_with(".RECIPEPREFIX") {
            self.shell = None;
        }
        if first.starts_with(".POSIX") {
            self.shell = self.shell.map(Shell::that_stops);
        }
        self.statement(lines);
    }

    fn statement(&mut self, lines: &[(usize, &str)]) {
        let start = lines.first().map_or(0, |(at, _)| *at);
        let text: String = lines.iter().map(|(_, line)| *line).collect();
        let (targets, name, value) = match split_at_sign(&text) {
            Some((name, value, '=')) => (None, name, value),
            Some((_, rest, _)) if starts_with_an_operator(rest) => {
                self.shell = None;
                return;
            }
            Some((targets, rest, _)) => {
                let (needs, inline) = split_at_recipe(rest);
                if let Some((name, value, '=')) = split_at_sign(needs) {
                    (Some(targets), name, value)
                } else {
                    self.in_rule = true;
                    let from = start + text.len() - inline.len();
                    let lines = (!inline.trim().is_empty()).then(|| inline_command(inline, from));
                    self.recipes.push(Recipe {
                        targets: targets.to_owned(),
                        is_conditional: false,
                        lines: lines.into_iter().collect(),
                    });
                    return;
                }
            }
            None => {
                self.in_rule = false;
                return;
            }
        };
        self.in_rule = false;
        let name = name.trim_end_matches([':', '?', '+', '!']);
        match name.split_ascii_whitespace().next_back() {
            Some("SHELL") => {
                let before = self.shell;
                match (shell(value, before), targets) {
                    (Some(shell), _) => self.shell = before.map(|_| shell),
                    (None, Some(targets)) => {
                        let names = targets.split_ascii_whitespace();
                        self.other_shells.extend(names.map(ToOwned::to_owned));
                    }
                    (None, None) if self.conditions.is_empty() => self.shell = None,
                    (None, None) => {}
                }
            }
            Some(".SHELLFLAGS") if stops_on_errors(value.split_ascii_whitespace()) => {
                self.shell = self.shell.map(Shell::that_stops);
            }
            _ => {}
        }
    }

    fn finish(self) -> Vec<Step> {
        let Some(mut shell) = self.shell else {
            return Vec::new();
        };
        if self.is_included && !shell.is_stated {
            shell = Shell::new("bash").that_stops();
        }
        let mut found = Vec::new();
        for recipe in self.recipes {
            let mut targets = recipe.targets.split_ascii_whitespace();
            if targets.any(|name| self.other_shells.contains(name))
                || self.one_shell && recipe.is_conditional
            {
                continue;
            }
            let mut open = Text::default();
            let last = recipe.lines.len().saturating_sub(1);
            for (at, line) in recipe.lines.into_iter().enumerate() {
                let directive = line.value.trim_start().starts_with('#');
                open.append(&line);
                if at == last || !directive && !self.one_shell {
                    let script = std::mem::take(&mut open);
                    if !is_for_windows(&script.value) {
                        found.push(expanded(&script, shell));
                    }
                }
            }
        }
        found
    }
}

fn is_bsd_directive(line: &str) -> bool {
    let words = line.trim_start().trim_start_matches('.');
    let word = words.split_ascii_whitespace().next();
    word.is_some_and(|word| BSD_DIRECTIVES.contains(&word))
}

fn starts_define(line: &str) -> bool {
    let words = line.split_ascii_whitespace();
    let mut words = words.skip_while(|word| matches!(*word, "override" | "export"));
    words.next() == Some("define")
        && words
            .next()
            .is_some_and(|name| !name.starts_with(['=', ':', '?', '+', '!']))
}

fn split_at_sign(text: &str) -> Option<(&str, &str, char)> {
    let mut depth = 0_usize;
    for (at, c) in text.char_indices() {
        match c {
            '#' if text.get(..at)?.ends_with('\\') => {}
            '(' | '{' => depth += 1,
            ')' | '}' => depth = depth.saturating_sub(1),
            '#' if depth == 0 => return None,
            '=' if depth == 0 => {
                return Some((text.get(..at)?, text.get(at + 1..)?, '='));
            }
            ':' if depth == 0 => {
                let rest = text.get(at + 1..)?;
                if !rest.trim_start_matches(':').starts_with('=') {
                    return Some((text.get(..at)?, rest, ':'));
                }
            }
            _ => {}
        }
    }
    None
}

fn starts_with_an_operator(rest: &str) -> bool {
    rest.split_once(':').is_some_and(|(name, after)| {
        name.len() > 1
            && name.bytes().all(|byte| byte.is_ascii_uppercase())
            && (after.is_empty() || after.starts_with(char::is_whitespace))
    })
}

fn split_at_recipe(text: &str) -> (&str, &str) {
    let mut depth = 0_usize;
    for (at, c) in text.char_indices() {
        match c {
            '(' | '{' => depth += 1,
            ')' | '}' => depth = depth.saturating_sub(1),
            '#' if text.get(..at).is_some_and(|before| before.ends_with('\\')) => {}
            '#' if depth == 0 => break,
            ';' if depth == 0 => {
                let recipe = text.get(at + 1..).unwrap_or_default();
                return (text.get(..at).unwrap_or_default(), recipe);
            }
            _ => {}
        }
    }
    (text, "")
}

fn inline_command(text: &str, from: usize) -> Text {
    let mut lines = Vec::new();
    let mut at = from;
    for line in text.split_inclusive('\n') {
        lines.push((at, line));
        at += line.len();
    }
    command(&lines)
}

fn shell(value: &str, before: Option<Shell>) -> Option<Shell> {
    let value = value.split('#').next().unwrap_or_default().trim();
    let mut words = value.split_ascii_whitespace();
    let is_same = matches!(words.clone().next(), Some("$(SHELL)" | "${SHELL}"));
    let last = words.next_back().filter(|_| value.starts_with('$'));
    let found = if is_same {
        before.map(|shell| Shell {
            stops: stops_on_errors(value.split_ascii_whitespace()),
            ..shell
        })
    } else if value.to_ascii_lowercase().contains("bash") {
        let flags = value.rsplit(')').next().unwrap_or(value);
        let bash = Shell {
            stops: stops_on_errors(flags.split_ascii_whitespace()),
            ..Shell::new("bash")
        };
        Some(Shell::known(value).unwrap_or(bash))
    } else {
        Shell::known(value).or_else(|| Shell::known(last?.trim_end_matches(')')))
    };
    let (shell, before) = found.zip(before.or(found))?;
    Some(Shell {
        name: if before.name == "bash" {
            "bash"
        } else {
            shell.name
        },
        stops: before.stops || shell.stops,
        is_stated: true,
    })
}

fn command(lines: &[(usize, &str)]) -> Text {
    let mut out = Text::default();
    for (count, (at, line)) in lines.iter().enumerate() {
        let mut inner = line.strip_prefix('\t').unwrap_or(line);
        if count == 0 {
            inner = inner.trim_start_matches([' ', '\t', '@', '-', '+']);
        }
        let end = inner.trim_end_matches(['\n', '\r']).len();
        let from = at + line.len() - inner.len();
        out.push(inner.get(..end).unwrap_or_default(), from);
        out.push("\n", from + end);
    }
    out
}

fn expanded(line: &Text, shell: Shell) -> Step {
    let mut source = Text::default();
    let mut filled: Vec<Range<usize>> = Vec::new();
    let mut at = 0;
    while let Some(rest) = line.value.get(at..).filter(|rest| !rest.is_empty()) {
        let place = line.place(at).unwrap_or_default();
        let plain = rest.find(['$', '\n']).unwrap_or(rest.len());
        let len = if plain > 0 {
            source.push(rest.get(..plain).unwrap_or_default(), place);
            plain
        } else if rest.starts_with('\n') {
            source.push("\n", place);
            1
        } else if rest.starts_with("$$") {
            source.push("$", place);
            2
        } else {
            let mut len = reference(rest);
            let start = source.value.len();
            let after = rest.get(len..).unwrap_or_default();
            let is_prefix = starts_command(&source.value) && starts_compound(after);
            if is_prefix {
                len += after.len() - after.trim_start_matches(PREFIXES).len();
            }
            let mask = if is_prefix { " " } else { "_" };
            source.push(&mask.repeat(len), place);
            filled.push(start..start + len);
            len
        };
        at += len;
    }
    Step::new(source, filled, Some(shell), vec![BACKSLASH_IN_A_COMMENT])
}

fn starts_compound(text: &str) -> bool {
    let attached = text.trim_start_matches(PREFIXES);
    let text = without_blanks(attached);
    let starts_with = |word: &str| {
        text.strip_prefix(word)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t', '\n']))
    };
    attached.starts_with("set ")
        || attached.starts_with("cd ")
        || text.starts_with("set -")
        || text.starts_with('(')
        || COMPOUND.into_iter().any(starts_with)
}

fn without_blanks(text: &str) -> &str {
    let mut rest = text;
    loop {
        let next = rest.trim_start_matches([' ', '\t']);
        let next = next.strip_prefix("\\\n").unwrap_or(next);
        if next.len() == rest.len() {
            return rest;
        }
        rest = next;
    }
}

fn starts_command(before: &str) -> bool {
    let mut rest = before;
    loop {
        let next = rest.trim_end_matches([' ', '\t']);
        let next = next.strip_suffix("\\\n").unwrap_or(next);
        if next.len() == rest.len() {
            break;
        }
        rest = next;
    }
    let ends_with = |word: &str| {
        rest.strip_suffix(word)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with([' ', '\t', '\n']))
    };
    rest.is_empty()
        || rest.ends_with([';', '&', '|', '(', '\n'])
        || ["{", "then", "do", "else", "!"].into_iter().any(ends_with)
}

fn reference(text: &str) -> usize {
    let mut chars = text.char_indices().skip(1);
    let Some((_, first)) = chars.next() else {
        return text.len();
    };
    let close = match first {
        '(' => ')',
        '{' => '}',
        c => return 1 + c.len_utf8(),
    };
    let mut depth = 1_usize;
    for (at, c) in chars {
        depth += usize::from(c == first);
        depth -= usize::from(c == close);
        if depth == 0 {
            return at + 1;
        }
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::steps;

    fn texts(source: &str) -> Vec<(String, String)> {
        let steps = steps(source, false).into_iter();
        steps
            .map(|step| {
                let (first, script) = step.text.split_once('\n').unwrap();
                let shell = first.strip_prefix("#!/bin/").unwrap();
                (script.to_owned(), shell.to_owned())
            })
            .collect()
    }

    #[test]
    fn every_line_of_a_recipe_is_a_script() {
        let source = "\
A := b
\tnot a recipe
all: a ; b $$x; \\
	c # d
x: A = b ; c
y: # ; c
\t@echo $$x $(A) $< ${B:%.c=$(C)}
ifdef X
\t-for i in 1; do \\
\t\techo $$i; \\
\tdone
endif

\t# shellcheck disable=SC2086
\t+echo $$y
define D
\techo d
endef
B = c
\techo not
$(T): %.o: %.c
\t$(Q)if a; then b; fi
\tif not exist a del b
";
        let found = texts(source);
        let scripts: Vec<&str> = found.iter().map(|(text, _)| text.as_str()).collect();
        assert_eq!(
            scripts,
            [
                "b $x; \\\nc # d\n",
                "echo $x ____ __ _____________\n",
                "for i in 1; do \\\n\techo $i; \\\ndone\n",
                "# shellcheck disable=SC2086\necho $y\n",
                "    if a; then b; fi\n",
            ]
        );
    }

    #[test]
    fn a_value_in_front_of_a_command_is_blank() {
        for (recipe, text) in [
            ("# a\n\t$(Q)if b; then c; fi", "# a\n    if b; then c; fi\n"),
            ("$(Q) \\\n\tif b; then c; fi", "     \\\nif b; then c; fi\n"),
            ("a && $(X) for b", "a &&      for b\n"),
            ("$(Q)cd a; $(Q)if b", "    cd a;     if b\n"),
            ("$(Q)set -e; a", "    set -e; a\n"),
            ("$(Q)[ -d a ]", "    [ -d a ]\n"),
            ("$(Q)function a { b; }", "    function a { b; }\n"),
            ("$(Q)@-if a", "      if a\n"),
            ("$(Q) set -e; a", "     set -e; a\n"),
            ("$(P) -if a", "____ -if a\n"),
            ("$(P) set a", "____ set a\n"),
            ("$(P)gcc a", "____gcc a\n"),
            ("a $(P) b", "a ____ b\n"),
        ] {
            let found = texts(&format!("a:\n\t{recipe}\n"));
            assert_eq!(found, [(text.to_owned(), "sh".to_owned())], "{recipe}");
        }
    }

    #[test]
    fn what_make_decides_later_is_left_out() {
        let count = |text: &str| texts(text).len();
        assert_eq!(count("a: SHELL := python3\na b:\n\tc\nd:\n\te\n"), 1);
        let branches = "a:\nifdef B\n\tc\nelse\n\td\nendif\ne:\n\tf\n";
        assert_eq!(count(branches), 3);
        assert_eq!(count(&format!(".ONESHELL:\n{branches}")), 1);
        let system = branches.replace("else", "else ifeq ($(OS),Windows_NT)");
        assert_eq!(count(&system), 2);
        let fails = "a:\nifdef B\n$(error c)\nelse\n\td\nendif\n\te\n";
        assert_eq!(count(fails), 2);
        assert_eq!(
            count("a\\#b: c\nexport A = to define b\nd:\n\te\n.if x == y\n\tf\n"),
            2
        );
        assert_eq!(
            count("a:\n\tIF b\n\tif EXIST b c\n\tfor %i in (*) do b\n"),
            1
        );
        assert_eq!(
            count(
                "define a=\nb:\n\tc\nendef\ndefine = a\nd: e \\# f ; g\n\th\n.  if y\n.warning a=b\n\ti\n"
            ),
            3
        );
        for line in [
            "include b",
            "export B",
            "$(info b)",
            "B = c",
            "define B\nendef",
        ] {
            assert_eq!(count(&format!("a: ; b\n{line}\n\tC += d\n")), 1, "{line}");
        }
        assert_eq!(count("\u{feff}.ONESHELL:\na:\n\tb\n\tc\n"), 1);
    }

    #[test]
    fn the_shell_of_the_makefile_counts() {
        for (setting, shell) in [
            ("", Some("sh")),
            ("SHELL = /bin/bash\n", Some("bash")),
            ("SHELL := /usr/bin/env bash\n", Some("bash")),
            ("SHELL := $(BASH)\n", Some("bash")),
            ("export SHELL ?= $(shell which bash)\n", Some("bash")),
            ("SHELL = python3\n", None),
            (".RECIPEPREFIX = >\n", None),
            ("!IF 1\n", None),
            ("package :MAKE: lib\n", None),
            ("b: C:/d E: f\n", Some("sh")),
            ("$(B): $(C:D=E): f\n", Some("sh")),
            ("test: SHELL := bash\n", Some("bash")),
            ("ifeq ($(OS),W)\nSHELL := cmd\nendif\n", Some("sh")),
            ("ifdef X\nendif\nSHELL := cmd\n", None),
        ] {
            let found = texts(&format!("{setting}a:\n\tb\n"));
            assert_eq!(found.first().map(|(_, shell)| &**shell), shell, "{setting}");
        }
        assert_eq!(texts(".ONESHELL:\na:\n\tb\n\tc\n").len(), 1);
        for (setting, shell) in [
            (".SHELLFLAGS := -eu -o pipefail -c", "sh -e"),
            (".SHELLFLAGS = -c", "sh"),
            (".SHELLFLAGS = -NoProfile", "sh"),
            (".SHELLFLAGS = -o errexit -c", "sh -e"),
            ("SHELL := /bin/sh -e", "sh -e"),
            ("SHELL := $(SHELL) -e", "sh -e"),
            ("SHELL := /bin/bash -o errexit", "bash -e"),
            ("SHELL := $(shell command -v dash)", "dash"),
            ("SHELL := $(shell which bash) -e", "bash -e"),
            ("SHELL := $(shell test -e /bin/bash && echo bash)", "bash"),
            ("SHELL := C:/Git/bin/sh.exe", "sh"),
            ("SHELL := /bin/busybox ash", "ash"),
            (".POSIX:", "sh -e"),
        ] {
            let found = texts(&format!("{setting}\na:\n\tb\n"));
            assert_eq!(found, [("b\n".to_owned(), shell.to_owned())], "{setting}");
        }
    }
}
