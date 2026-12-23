use std::ops::Range;

use super::embedded::{Step, known};
use super::text::Text;

const CONDITIONS: [&str; 7] = [
    "ifeq", "ifneq", "ifdef", "ifndef", "else", "endif", "include",
];
const COMPOUND: [&str; 8] = ["if", "for", "while", "until", "case", "[[", "{", "!"];

pub(super) fn steps(source: &str) -> Vec<Step> {
    let mut reader = Reader {
        shell: Some("sh"),
        ..Reader::default()
    };
    let mut lines = Vec::new();
    let mut at = 0;
    for line in source.split_inclusive('\n') {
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
    shell: Option<&'static str>,
    recipes: Vec<Recipe>,
    in_rule: bool,
    defines: usize,
    one_shell: bool,
    is_foreign: bool,
}

#[derive(Default)]
struct Recipe {
    lines: Vec<Text>,
}

impl Reader {
    fn logical(&mut self, lines: &[(usize, &str)]) {
        let Some((_, first)) = lines.first() else {
            return;
        };
        let word = first.split_ascii_whitespace().next().unwrap_or_default();
        if self.defines > 0 {
            self.defines += usize::from(word == "define");
            self.defines -= usize::from(word == "endef");
        } else if first.starts_with('\t') && self.in_rule {
            if let Some(recipe) = self.recipes.last_mut() {
                recipe.lines.push(command(lines));
            }
        } else if word == "define"
            || matches!(word, "override" | "export") && first.contains(" define ")
        {
            self.defines = 1;
        } else if !word.is_empty() && !word.starts_with(['#', '.']) && !CONDITIONS.contains(&word) {
            self.statement(lines);
        } else if word.starts_with('.') {
            self.special(lines);
        }
        self.is_foreign |= first.starts_with('!') && self.defines == 0;
    }

    fn special(&mut self, lines: &[(usize, &str)]) {
        let first = lines.first().map_or("", |(_, line)| line);
        self.one_shell |= first.starts_with(".ONESHELL");
        self.is_foreign |= first.starts_with(".RECIPEPREFIX");
        self.statement(lines);
    }

    fn statement(&mut self, lines: &[(usize, &str)]) {
        let text: String = lines.iter().map(|(_, line)| *line).collect();
        let (name, value) = match split_at_sign(&text) {
            Some((name, value, '=')) => (name, value),
            Some((_, rest, _)) => {
                if let Some((name, value, '=')) = split_at_sign(rest) {
                    (name, value)
                } else {
                    self.in_rule = true;
                    self.recipes.push(Recipe::default());
                    return;
                }
            }
            None => return,
        };
        self.in_rule = false;
        let name = name.trim_end_matches([':', '?', '+', '!']);
        if name.split_ascii_whitespace().next_back() == Some("SHELL") {
            self.shell = self.shell.and_then(|before| shell(value, before));
        }
    }

    fn finish(self) -> Vec<Step> {
        let Some(shell) = self.shell.filter(|_| !self.is_foreign) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for recipe in self.recipes {
            let mut open = Text::default();
            let last = recipe.lines.len().saturating_sub(1);
            for (at, line) in recipe.lines.into_iter().enumerate() {
                let directive = line.value.trim_start().starts_with('#');
                open.append(&line);
                if at == last || !directive && !self.one_shell {
                    let script = std::mem::take(&mut open);
                    let mut words = script.value.split_ascii_whitespace();
                    let is_batch = words.next() == Some("if")
                        && matches!(words.find(|word| *word != "not"), Some("exist"));
                    if !is_batch {
                        found.push(expanded(&script, shell));
                    }
                }
            }
        }
        found
    }
}

fn split_at_sign(text: &str) -> Option<(&str, &str, char)> {
    let mut depth = 0_usize;
    for (at, c) in text.char_indices() {
        match c {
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

fn shell(value: &str, before: &'static str) -> Option<&'static str> {
    let value = value.split('#').next().unwrap_or_default().trim();
    let words = value.strip_prefix("/usr/bin/env").unwrap_or(value).trim();
    let found = known(words).map(|(shell, _)| shell);
    let found = found.or_else(|| value.contains("bash").then_some("bash"))?;
    Some(if before == "bash" { before } else { found })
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

fn expanded(line: &Text, shell: &'static str) -> Step {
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
            let len = reference(rest);
            let start = source.value.len();
            let after = rest.get(len..).unwrap_or_default();
            let is_prefix = source.value.trim().is_empty() && starts_compound(after);
            let filler = if is_prefix { " " } else { "_" };
            source.push(&filler.repeat(len), place);
            filled.push(start..start + len);
            len
        };
        at += len;
    }
    let text = source.value.clone();
    Step::new((source, &text, filled), (shell, ""), Vec::new())
}

fn starts_compound(text: &str) -> bool {
    let text = text.trim_start_matches([' ', '\t', '@', '-', '+']);
    let first = text.split(|c: char| c.is_ascii_whitespace()).next();
    text.starts_with('(') || first.is_some_and(|word| COMPOUND.contains(&word))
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

    fn texts(source: &str) -> Vec<(String, &'static str)> {
        let steps = steps(source).into_iter();
        steps.map(|step| (step.text, step.shell)).collect()
    }

    #[test]
    fn every_line_of_a_recipe_is_a_script() {
        let source = "\
A := b
\tnot a recipe
all: a ; b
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
                "echo $x ____ __ _____________\n",
                "for i in 1; do \\\n\techo $i; \\\ndone\n",
                "# shellcheck disable=SC2086\necho $y\n",
                "    if a; then b; fi\n",
            ]
        );
    }

    #[test]
    fn the_shell_of_the_makefile_counts() {
        for (setting, shell) in [
            ("", Some("sh")),
            ("SHELL = /bin/bash\n", Some("bash")),
            ("SHELL := /usr/bin/env bash\n", Some("bash")),
            ("export SHELL ?= $(shell which bash)\n", Some("bash")),
            ("SHELL = python3\n", None),
            (".RECIPEPREFIX = >\n", None),
            ("!IF 1\n", None),
            ("test: SHELL := bash\n", Some("bash")),
        ] {
            let found = texts(&format!("{setting}a:\n\tb\n"));
            assert_eq!(found.first().map(|(_, shell)| *shell), shell, "{setting}");
        }
        assert_eq!(texts(".ONESHELL:\na:\n\tb\n\tc\n").len(), 1);
    }
}
